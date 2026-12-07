// SPDX-License-Identifier: GPL-2.0-or-later
/** @file
 * The Android app's < + > bar, across the top of an XTXP document's window.
 *   <  pauses merging both ways (truly offline); while paused it shows a
 *      pause sign and lists the changes waiting to go out.
 *   +  merges both ways now.
 *   >  lists remotes, {host}/{path}@{name}, with their connection state;
 *      add and remove them.
 */
#ifndef INKSCAPE_XTXP_BAR_H
#define INKSCAPE_XTXP_BAR_H

#include <gtkmm/box.h>
#include <gtkmm/button.h>
#include <gtkmm/entry.h>
#include <gtkmm/label.h>
#include <gtkmm/menubutton.h>
#include <gtkmm/popover.h>

namespace Inkscape::Xtxp {

class Session;

class Bar : public Gtk::Box
{
public:
    explicit Bar(Session &session);
    /** Shows the session's status as it is now. */
    void refresh();

private:
    void rebuild_remotes();

    Session &_session;
    Gtk::Button _back;
    Gtk::Button _merge;
    Gtk::MenuButton _remotes;
    Gtk::Popover _pending_popover;
    Gtk::Box _pending_box{Gtk::ORIENTATION_VERTICAL, 4};
    Gtk::Popover _remotes_popover;
    Gtk::Box _remotes_box{Gtk::ORIENTATION_VERTICAL, 4};
    Gtk::Entry _new_remote;
};

} // namespace Inkscape::Xtxp

#endif
