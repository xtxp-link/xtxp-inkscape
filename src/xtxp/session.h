// SPDX-License-Identifier: GPL-2.0-or-later
/** @file
 * One open XTXP document: the successor of Inkboard's SessionManager. The
 * muppet (Rust, xtxp-core.h) holds the session and the live connection;
 * this ties it to the Inkscape document, its window and the < + > bar.
 */
#ifndef INKSCAPE_XTXP_SESSION_H
#define INKSCAPE_XTXP_SESSION_H

#include <atomic>
#include <glibmm/dispatcher.h>
#include <memory>
#include <sigc++/connection.h>
#include <string>
#include <map>
#include <thread>

#include "xtxp/live.h"
#include "xtxp/node-map.h"
#include "xtxp/observer.h"
#include "xtxp/xtxp-core.h"

class SPDocument;
class InkscapeWindow;

namespace Inkscape::XML {
class Document;
}

namespace Inkscape::Xtxp {

class Bar;

/** The address the open dialog starts with. */
inline constexpr char const *DEFAULT_ADDRESS = "xtxp-worker.campey.workers.dev/xtxp-logo@main";

/** Where a session for `address` keeps its files. */
std::string session_dir(std::string const &address);

class Session : public OpSink
{
public:
    /** Opens `address` in a new window: fetches it first if this computer
     *  has never had it, then follows it live. Errors are shown in a dialog. */
    static void open(std::string const &address);

    /** The open session whose document this is, or null. */
    static Session *for_xml(XML::Document const *xml);

    ~Session() override;

    std::vector<std::string> apply(std::string const &ops_json, std::string const &summary, bool live) override;
    void live_attr(XML::Node *node, char const *name, std::string const &value);
    /** After a commit, sends the real value of each attribute streamed live
     *  that the commit didn't write: Inkscape may store a dragged rect as
     *  x/y and drop the transform it streamed, for instance. */
    void settle_live();

    // The bar's controls.
    struct Remote
    {
        std::string address;
        bool connected;
        std::string error;
    };
    struct Status
    {
        bool paused = false;
        bool connected = false;
        std::vector<std::string> pending;
        std::vector<Remote> remotes;
    };
    Status status() const;
    void set_paused(bool paused);
    void merge_now();
    bool add_remote(std::string const &address, std::string &error);
    void remove_remote(std::string const &address);

private:
    explicit Session(XtxpBridge *bridge);
    void fetch_then_show();
    void show();
    void changed();
    void close();

    XtxpBridge *_bridge;
    SPDocument *_doc = nullptr;
    InkscapeWindow *_window = nullptr;
    Bar *_bar = nullptr;
    NodeMap _map;
    Observer _observer;
    Throttle _throttle;
    Glib::Dispatcher _changed;
    Glib::Dispatcher _fetched;
    std::thread _worker; // the first fetch, then each merge
    std::atomic<bool> _busy{false};
    std::string _fetch_error;
    sigc::connection _flush_timer;
    sigc::connection _zoom;
    sigc::connection _destroyed;
    sigc::connection _commit;
    std::map<std::pair<std::string, std::string>, std::string> _live_sent; // (key, name) -> value
};

} // namespace Inkscape::Xtxp

#endif
