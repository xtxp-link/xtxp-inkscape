// SPDX-License-Identifier: GPL-2.0-or-later
#include "xtxp/actions.h"

#include <giomm/application.h>
#include <gtkmm/dialog.h>
#include <gtkmm/entry.h>
#include <gtkmm/label.h>

#include "inkscape-application.h"
#include "xtxp/session.h"

namespace {

void open_dialog()
{
    Gtk::Dialog d("Open XTXP Document", true);
    auto box = d.get_content_area();
    box->set_spacing(8);
    box->set_margin_start(12);
    box->set_margin_end(12);
    box->set_margin_top(12);
    Gtk::Label hint("Address: host/document@session, or the page URL https://host/d/document/");
    hint.set_xalign(0);
    Gtk::Entry entry;
    entry.set_text(Inkscape::Xtxp::DEFAULT_ADDRESS);
    entry.set_width_chars(48);
    entry.set_activates_default(true);
    box->pack_start(hint);
    box->pack_start(entry);
    d.add_button("Cancel", Gtk::RESPONSE_CANCEL);
    d.add_button("Open", Gtk::RESPONSE_OK);
    d.set_default_response(Gtk::RESPONSE_OK);
    d.show_all();
    if (d.run() == Gtk::RESPONSE_OK) {
        std::string address = entry.get_text();
        d.hide();
        Inkscape::Xtxp::Session::open(address);
    }
}

} // namespace

void add_actions_xtxp(InkscapeApplication *app)
{
    if (auto gapp = app->gio_app()) {
        gapp->add_action("xtxp-open", sigc::ptr_fun(&open_dialog));
        // inkscape --with-gui --actions="xtxp-open-address:http://127.0.0.1:8090/logo@main"
        gapp->add_action_with_parameter("xtxp-open-address", Glib::VARIANT_TYPE_STRING,
                                        [](Glib::VariantBase const &v) {
                                            auto address =
                                                Glib::VariantBase::cast_dynamic<Glib::Variant<Glib::ustring>>(v).get();
                                            Inkscape::Xtxp::Session::open(address);
                                        });
    }
}
