// SPDX-License-Identifier: GPL-2.0-or-later
#include "xtxp/session.h"

#include <glibmm/main.h>
#include <glibmm/miscutils.h>
#include <gtkmm/messagedialog.h>
#include <unordered_map>

#include "document-undo.h"
#include "document.h"
#include "inkscape-application.h"
#include "inkscape-window.h"
#include "ui/widget/desktop-widget.h"
#include "xml/document.h"
#include "xml/node.h"
#include "xtxp/applier.h"
#include "xtxp/bar.h"
#include "xtxp/json.h"

namespace json = boost::json;

namespace Inkscape::Xtxp {

namespace {

std::unordered_map<XML::Document const *, Session *> &sessions()
{
    static std::unordered_map<XML::Document const *, Session *> s;
    return s;
}

/// Takes a string the muppet returned.
std::string take(char *s)
{
    std::string out = s ? s : "";
    xtxp_string_free(s);
    return out;
}

void show_error(std::string const &what, std::string const &why)
{
    Gtk::MessageDialog d(what, false, Gtk::MESSAGE_ERROR, Gtk::BUTTONS_OK, true);
    d.set_secondary_text(why);
    d.run();
}

void on_change(void *user)
{
    // From the follow thread: hop to the main loop.
    static_cast<Glib::Dispatcher *>(user)->emit();
}

} // namespace

std::string session_dir(std::string const &address)
{
    std::string name = address;
    for (auto &c : name) {
        if (!g_ascii_isalnum(c) && c != '.' && c != '_' && c != '-') {
            c = '_';
        }
    }
    return Glib::build_filename(Glib::get_user_data_dir(), "inkscape", "xtxp", name);
}

Session *Session::for_xml(XML::Document const *xml)
{
    auto it = sessions().find(xml);
    return it == sessions().end() ? nullptr : it->second;
}

Session::Session(XtxpBridge *bridge)
    : _bridge(bridge)
    , _observer(_map, *this)
    , _throttle(steady_ms)
{
    _changed.connect([this] { changed(); });
    _fetched.connect([this] {
        if (_worker.joinable()) {
            _worker.join();
        }
        if (!_fetch_error.empty()) {
            show_error("Couldn't open the XTXP document", _fetch_error);
            delete this;
            return;
        }
        show();
    });
}

Session::~Session()
{
    if (_worker.joinable()) {
        _worker.join();
    }
    close();
}

void Session::open(std::string const &address)
{
    char *err = nullptr;
    auto dir = session_dir(address);
    g_mkdir_with_parents(dir.c_str(), 0700);
    XtxpBridge *b = xtxp_open(dir.c_str(), address.c_str(), &err);
    if (!b) {
        show_error("Couldn't open the XTXP document", take(err));
        return;
    }
    auto s = new Session(b);
    s->fetch_then_show();
}

void Session::fetch_then_show()
{
    if (xtxp_is_empty(_bridge) != 1) {
        // Known here already: show it now, the follow brings it up to date.
        show();
        return;
    }
    // Never had it: fetch it first (a long history can take a while).
    _worker = std::thread([this] {
        char *err = nullptr;
        if (xtxp_merge_now(_bridge, &err) != 0 || xtxp_is_empty(_bridge) == 1) {
            _fetch_error = err ? take(err) : "The document is empty.";
        }
        _fetched.emit();
    });
}

void Session::show()
{
    std::string svg = take(xtxp_snapshot(_bridge));
    _doc = SPDocument::createNewDocFromMem(svg.data(), svg.size(), true);
    if (!_doc) {
        show_error("Couldn't open the XTXP document", "Inkscape couldn't read the drawing.");
        delete this;
        return;
    }
    {
        DocumentUndo::ScopedInsensitive quiet(_doc);
        _map.adopt_marked(_doc->getReprRoot());
    }
    sessions()[_doc->getReprDoc()] = this;
    _observer.attach(_doc->getReprRoot());

    auto app = InkscapeApplication::instance();
    app->document_add(_doc);
    // Take over the blank window Inkscape starts with, as File > Open does.
    auto blank = app->get_active_window();
    auto old = blank ? blank->get_document() : nullptr;
    if (old && old != _doc && old->getVirgin() && !old->getDocumentFilename() &&
        !old->isModifiedSinceSave()) {
        app->document_swap(blank, _doc);
        app->document_close(old);
        _window = blank;
    } else {
        _window = app->window_open(_doc);
    }
    if (_window) {
        // Fit the drawing once the canvas has its size.
        _zoom = Glib::signal_timeout().connect(
            [w = _window] {
                w->activate_action("canvas-zoom-page");
                return false;
            },
            1000);
        _bar = Gtk::make_managed<Bar>(*this);
        auto dtw = _window->get_desktop_widget();
        dtw->pack_end(*_bar, false, true); // packed last at the end: on top
        _bar->show_all();
    }
    _destroyed = _doc->connectDestroy([this] { delete this; });
    _commit = _doc->connectCommit([this] { settle_live(); });
    _flush_timer = Glib::signal_timeout().connect_seconds(
        [this] {
            xtxp_flush(_bridge);
            if (_bar) {
                _bar->refresh(); // the connected dot changes without edits
            }
            return true;
        },
        2);
    xtxp_start_follow(_bridge, on_change, &_changed);
    changed();
}

void Session::close()
{
    _flush_timer.disconnect();
    _zoom.disconnect();
    _commit.disconnect();
    _destroyed.disconnect();
    _observer.detach();
    if (_doc) {
        sessions().erase(_doc->getReprDoc());
    }
    if (_bridge) {
        xtxp_close(_bridge); // stops the follow thread first
        _bridge = nullptr;
    }
}

void Session::changed()
{
    if (!_doc || !_bridge) {
        return;
    }
    std::string patches = take(xtxp_take_patches(_bridge));
    try {
        apply_patches(*_doc->getReprDoc(), _doc, _map, _observer, patches);
    } catch (std::exception const &e) {
        g_warning("XTXP: couldn't apply remote changes: %s", e.what());
    }
    if (_bar) {
        _bar->refresh();
    }
}

std::vector<std::string> Session::apply(std::string const &ops_json, std::string const &summary, bool live)
{
    char *err = nullptr;
    char *keys = xtxp_apply_local(_bridge, ops_json.c_str(), summary.c_str(), live ? 1 : 0, &err);
    if (!keys) {
        g_warning("XTXP: edit not sent: %s", err ? err : "?");
        xtxp_string_free(err);
        return {};
    }
    std::vector<std::string> out;
    auto const parsed = json::parse(take(keys));
    for (auto const &k : parsed.as_array()) {
        out.emplace_back(k.as_string());
    }
    if (_bar && !live) {
        _bar->refresh();
    }
    return out;
}

void Session::live_attr(XML::Node *node, char const *name, std::string const &value)
{
    auto k = _map.key(node);
    if (!k || _observer.muted() || !_throttle.due(node, name)) {
        return;
    }
    json::array ops;
    ops.emplace_back(json::object{{"op", "attr"}, {"node", *k}, {"name", name}, {"value", value}});
    apply(json::serialize(ops), attr_summary(*node, name), true);
    _live_sent[{*k, name}] = value;
}

void Session::settle_live()
{
    if (_live_sent.empty()) {
        return;
    }
    json::array ops;
    for (auto const &[at, sent] : _live_sent) {
        auto node = _map.node(at.first);
        if (!node) {
            continue; // gone; its removal was sent
        }
        auto actual = node->attribute(at.second.c_str());
        if (actual && sent == actual) {
            continue;
        }
        ops.emplace_back(json::object{{"op", "attr"},
                                      {"node", at.first},
                                      {"name", at.second},
                                      {"value", actual ? json::value(actual) : json::value(nullptr)}});
    }
    _live_sent.clear();
    if (!ops.empty()) {
        apply(json::serialize(ops), "Finished a drag", false);
    }
}

Session::Status Session::status() const
{
    Status st;
    auto v = json::parse(take(xtxp_status(_bridge)));
    auto const &o = v.as_object();
    st.paused = o.at("paused").as_bool();
    st.connected = o.at("connected").as_bool();
    for (auto const &p : o.at("pending").as_array()) {
        st.pending.emplace_back(p.as_string());
    }
    for (auto const &r : o.at("remotes").as_array()) {
        auto const &ro = r.as_object();
        auto const &e = ro.at("last_error");
        st.remotes.push_back({std::string(ro.at("address").as_string()), ro.at("connected").as_bool(),
                              e.is_null() ? "" : std::string(e.as_string())});
    }
    return st;
}

void Session::set_paused(bool paused)
{
    xtxp_set_paused(_bridge, paused ? 1 : 0);
    changed();
}

void Session::merge_now()
{
    if (_busy) {
        return; // one at a time
    }
    if (_worker.joinable()) {
        _worker.join();
    }
    _busy = true;
    _worker = std::thread([this] {
        char *err = nullptr;
        if (xtxp_merge_now(_bridge, &err) != 0) {
            g_warning("XTXP: merge failed: %s", err ? err : "?");
            xtxp_string_free(err);
        }
        _busy = false;
        _changed.emit();
    });
}

bool Session::add_remote(std::string const &address, std::string &error)
{
    char *err = nullptr;
    if (xtxp_add_remote(_bridge, address.c_str(), &err) != 0) {
        error = take(err);
        return false;
    }
    changed();
    return true;
}

void Session::remove_remote(std::string const &address)
{
    xtxp_remove_remote(_bridge, address.c_str());
    changed();
}

} // namespace Inkscape::Xtxp
