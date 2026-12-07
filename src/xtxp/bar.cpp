// SPDX-License-Identifier: GPL-2.0-or-later
#include "xtxp/bar.h"

#include <gtkmm/separator.h>

#include "xtxp/session.h"

namespace Inkscape::Xtxp {

namespace {
Gtk::Label *label(std::string const &text)
{
    auto l = Gtk::make_managed<Gtk::Label>(text);
    l->set_xalign(0);
    return l;
}
} // namespace

Bar::Bar(Session &session)
    : Gtk::Box(Gtk::ORIENTATION_HORIZONTAL, 0)
    , _session(session)
{
    set_name("XtxpBar");
    set_homogeneous(true);
    for (Gtk::Widget *w : std::initializer_list<Gtk::Widget *>{&_back, &_merge, &_remotes}) {
        w->set_hexpand(true);
        pack_start(*w, true, true);
    }
    get_style_context()->add_class("linked");

    _back.set_tooltip_text("Pause merging both ways (work offline), or resume");
    _back.signal_clicked().connect([this] {
        bool pause = !_session.status().paused;
        _session.set_paused(pause);
        if (pause) {
            _pending_popover.popup();
        }
    });
    _pending_popover.set_relative_to(_back);
    _pending_box.set_margin_start(8);
    _pending_box.set_margin_end(8);
    _pending_box.set_margin_top(8);
    _pending_box.set_margin_bottom(8);
    _pending_popover.add(_pending_box);

    _merge.set_label("+");
    _merge.set_tooltip_text("Merge both ways now");
    _merge.signal_clicked().connect([this] { _session.merge_now(); });

    _remotes.set_tooltip_text("Remotes");
    _remotes.set_popover(_remotes_popover);
    _remotes_box.set_margin_start(8);
    _remotes_box.set_margin_end(8);
    _remotes_box.set_margin_top(8);
    _remotes_box.set_margin_bottom(8);
    _remotes_popover.add(_remotes_box);
    _new_remote.set_placeholder_text("host/document@main");
    _new_remote.set_width_chars(36);
    _new_remote.signal_activate().connect([this] {
        std::string error;
        if (_session.add_remote(_new_remote.get_text(), error)) {
            _new_remote.set_text("");
        } else {
            _new_remote.set_tooltip_text(error);
        }
    });
    _remotes.signal_toggled().connect([this] {
        if (_remotes.get_active()) {
            rebuild_remotes();
        }
    });
    refresh();
}

void Bar::refresh()
{
    auto st = _session.status();
    auto n = st.pending.size();
    if (st.paused) {
        _back.set_label(n ? "⏸ " + std::to_string(n) : "⏸");
    } else {
        _back.set_label(n ? "< " + std::to_string(n) : "<");
    }
    for (auto c : _pending_box.get_children()) {
        _pending_box.remove(*c);
        delete c;
    }
    _pending_box.pack_start(*label(n ? "Waiting to merge:" : "Nothing waiting to merge."));
    for (auto const &p : st.pending) {
        _pending_box.pack_start(*label("• " + p));
    }
    _pending_box.show_all();

    std::string first = st.remotes.empty() ? "no remote" : st.remotes.front().address;
    _remotes.set_label("> " + first + (st.connected ? "  ●" : "  ○"));
    if (_remotes.get_active()) {
        rebuild_remotes();
    }
}

void Bar::rebuild_remotes()
{
    auto st = _session.status();
    for (auto c : _remotes_box.get_children()) {
        _remotes_box.remove(*c);
        if (c != &_new_remote) {
            delete c;
        }
    }
    for (auto const &r : st.remotes) {
        auto row = new Gtk::Box(Gtk::ORIENTATION_HORIZONTAL, 6);
        auto dot = label(r.connected ? "●" : "○");
        dot->set_tooltip_text(r.connected ? "Connected, trusted both ways" : (r.error.empty() ? "Not connected" : r.error));
        row->pack_start(*dot, false, false);
        row->pack_start(*label(r.address), true, true);
        auto remove = Gtk::make_managed<Gtk::Button>("✕");
        remove->set_relief(Gtk::RELIEF_NONE);
        std::string address = r.address;
        remove->signal_clicked().connect([this, address] { _session.remove_remote(address); });
        row->pack_start(*remove, false, false);
        _remotes_box.pack_start(*row);
    }
    _remotes_box.pack_start(*Gtk::make_managed<Gtk::Separator>());
    _remotes_box.pack_start(_new_remote);
    _remotes_box.show_all();
}

} // namespace Inkscape::Xtxp
