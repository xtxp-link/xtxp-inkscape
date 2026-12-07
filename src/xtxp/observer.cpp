// SPDX-License-Identifier: GPL-2.0-or-later
#include "xtxp/observer.h"

#include <glib.h>

#include "xml/attribute-record.h"
#include "xml/node.h"
#include "xtxp/filter.h"
#include "xtxp/json.h"
#include "xtxp/node-map.h"

namespace json = boost::json;

namespace Inkscape::Xtxp {

namespace {

void escape(std::string &out, char const *s, bool attr)
{
    for (; *s; ++s) {
        switch (*s) {
            case '&': out += "&amp;"; break;
            case '<': out += "&lt;"; break;
            case '>': out += "&gt;"; break;
            case '"': out += attr ? "&quot;" : "\""; break;
            default: out += *s;
        }
    }
}

void write(std::string &out, XML::Node const &node)
{
    if (node.type() == XML::NodeType::TEXT_NODE) {
        escape(out, node.content() ? node.content() : "", false);
        return;
    }
    if (!synced_element(node)) {
        return;
    }
    auto name = xmesh_name(node.name());
    out += '<';
    out += name;
    for (auto const &a : node.attributeList()) {
        char const *k = g_quark_to_string(a.key);
        if (!synced_attr(k)) {
            continue;
        }
        out += ' ';
        out += k;
        out += "=\"";
        escape(out, a.value.pointer() ? a.value.pointer() : "", true);
        out += '"';
    }
    out += '>';
    for (auto c = node.firstChild(); c; c = c->next()) {
        write(out, *c);
    }
    out += "</";
    out += name;
    out += '>';
}

json::value maybe(std::string const *s)
{
    return s ? json::value(*s) : json::value(nullptr);
}

std::string ops(json::object op)
{
    json::array a;
    a.emplace_back(std::move(op));
    return json::serialize(a);
}

} // namespace

std::string fragment_xml(XML::Node const &node)
{
    std::string out;
    write(out, node);
    return out;
}

std::string attr_summary(XML::Node const &node, char const *name)
{
    char const *id = node.attribute("id");
    return std::string("Changed ") + name + " on " + (id ? id : xmesh_name(node.name()));
}

Observer::Observer(NodeMap &map, OpSink &sink)
    : _map(map)
    , _sink(sink)
{}

Observer::~Observer() { detach(); }

void Observer::attach(XML::Node *root)
{
    detach();
    _root = root;
    _root->addSubtreeObserver(*this);
}

void Observer::detach()
{
    if (_root) {
        _root->removeSubtreeObserver(*this);
        _root = nullptr;
    }
}

void Observer::send(std::string const &ops_json, std::string const &summary, bool live, XML::Node *created)
{
    auto keys = _sink.apply(ops_json, summary, live);
    if (created) {
        _map.put_subtree(created, keys);
    }
}

void Observer::notifyChildAdded(XML::Node &parent, XML::Node &child, XML::Node *)
{
    if (muted()) {
        return;
    }
    auto pk = _map.key(&parent);
    if (!pk) {
        return;
    }
    if (child.type() == XML::NodeType::TEXT_NODE) {
        send_text(child);
        return;
    }
    if (!synced_element(child)) {
        return;
    }
    char const *id = child.attribute("id");
    send(ops({{"op", "insert"}, {"parent", *pk}, {"after", maybe(_map.key_before(&child))},
              {"xml", fragment_xml(child)}}),
         std::string("Added ") + (id ? id : xmesh_name(child.name())), false, &child);
}

void Observer::notifyChildRemoved(XML::Node &parent, XML::Node &child, XML::Node *prev)
{
    if (muted()) {
        return;
    }
    auto pk = _map.key(&parent);
    if (!pk) {
        return;
    }
    if (child.type() == XML::NodeType::TEXT_NODE) {
        // Emptied rather than removed: the text node's place is still known.
        std::string const *after = nullptr;
        for (auto p = prev; p; p = p->prev()) {
            if (synced_element(*p) && (after = _map.key(p))) {
                break;
            }
        }
        send(ops({{"op", "text"}, {"parent", *pk}, {"after", maybe(after)}, {"value", ""}}), "Changed text");
        return;
    }
    auto k = _map.key(&child);
    if (!k) {
        return;
    }
    char const *id = child.attribute("id");
    send(ops({{"op", "remove"}, {"node", *k}}), std::string("Removed ") + (id ? id : xmesh_name(child.name())));
    _map.forget_subtree(&child);
}

void Observer::notifyChildOrderChanged(XML::Node &parent, XML::Node &child, XML::Node *, XML::Node *)
{
    if (muted()) {
        return;
    }
    auto pk = _map.key(&parent);
    auto k = _map.key(&child);
    if (!pk || !k) {
        return;
    }
    char const *id = child.attribute("id");
    // A move is a delete and a copy in Xmesh: the subtree comes back with new keys.
    send(ops({{"op", "move"}, {"node", *k}, {"parent", *pk}, {"after", maybe(_map.key_before(&child))}}),
         std::string("Reordered ") + (id ? id : xmesh_name(child.name())), false, &child);
}

void Observer::send_text(XML::Node &text)
{
    auto parent = text.parent();
    auto pk = parent ? _map.key(parent) : nullptr;
    if (!pk) {
        return;
    }
    send(ops({{"op", "text"}, {"parent", *pk}, {"after", maybe(_map.key_before(&text))},
              {"value", text.content() ? text.content() : ""}}),
         "Changed text");
}

void Observer::notifyContentChanged(XML::Node &node, Util::ptr_shared, Util::ptr_shared)
{
    if (!muted() && node.type() == XML::NodeType::TEXT_NODE) {
        send_text(node);
    }
}

void Observer::notifyAttributeChanged(XML::Node &node, GQuark name, Util::ptr_shared, Util::ptr_shared new_value)
{
    if (muted()) {
        return;
    }
    char const *n = g_quark_to_string(name);
    auto k = _map.key(&node);
    if (!k || !synced_attr(n)) {
        return;
    }
    json::value v = new_value.pointer() ? json::value(new_value.pointer()) : json::value(nullptr);
    send(ops({{"op", "attr"}, {"node", *k}, {"name", n}, {"value", v}}), attr_summary(node, n));
}

} // namespace Inkscape::Xtxp
