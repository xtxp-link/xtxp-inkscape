// SPDX-License-Identifier: GPL-2.0-or-later
#include "xtxp/applier.h"

#include <optional>
#include <unordered_set>
#include <vector>

#include "document-undo.h"
#include "document.h"
#include "gc-anchored.h"
#include "xml/document.h"
#include "xml/attribute-record.h"
#include "xml/node.h"
#include "xml/repr.h"
#include "xtxp/filter.h"
#include "xtxp/json.h"
#include "xtxp/node-map.h"
#include "xtxp/observer.h"

namespace json = boost::json;

namespace Inkscape::Xtxp {

namespace {

/// A new element from marked XML, built in `xml`, mapped and unmarked.
XML::Node *build(XML::Document &xml, NodeMap &map, std::string const &marked)
{
    XML::Document *tmp = sp_repr_read_mem(marked.data(), marked.size(), SP_SVG_NS_URI);
    if (!tmp || !tmp->root()) {
        if (tmp) {
            GC::release(tmp);
        }
        return nullptr;
    }
    XML::Node *node = tmp->root()->duplicate(&xml);
    GC::release(tmp);
    // Fragments are written as standalone documents: drop their namespace declarations.
    for (auto const &a : std::vector(node->attributeList().begin(), node->attributeList().end())) {
        std::string k = g_quark_to_string(a.key);
        if (k == "xmlns" || k.rfind("xmlns:", 0) == 0) {
            node->removeAttribute(k.c_str());
        }
    }
    map.adopt_marked(node);
    return node;
}

/// The nearest synced child before `node` (text or element), or null.
XML::Node *synced_before(XML::Node *node)
{
    for (auto p = node->prev(); p; p = p->prev()) {
        if (synced_child(*p)) {
            return p;
        }
    }
    return nullptr;
}

struct Pass
{
    XML::Document &xml;
    NodeMap &map;
    std::unordered_set<std::string> kept; // keys some Children patch keeps
    std::vector<XML::Node *> limbo;       // detached, maybe kept elsewhere

    void children(XML::Node *parent, json::array const &list)
    {
        // What should be there, in order.
        std::vector<XML::Node *> want;
        std::vector<XML::Node *> texts;
        for (auto c = parent->firstChild(); c; c = c->next()) {
            if (c->type() == XML::NodeType::TEXT_NODE) {
                texts.push_back(c);
            }
        }
        std::size_t next_text = 0;
        std::unordered_set<XML::Node *> created;
        for (auto const &v : list) {
            auto const &c = v.as_object();
            auto kind = c.at("kind").as_string();
            if (kind == "keep") {
                if (auto n = map.node(std::string(c.at("key").as_string()))) {
                    want.push_back(n);
                }
            } else if (kind == "text") {
                std::string value(c.at("value").as_string());
                XML::Node *t;
                if (next_text < texts.size()) {
                    t = texts[next_text++];
                    if (value != (t->content() ? t->content() : "")) {
                        t->setContent(value.c_str());
                    }
                } else {
                    t = xml.createTextNode(value.c_str());
                    created.insert(t);
                }
                want.push_back(t);
            } else if (kind == "new") {
                if (auto n = build(xml, map, std::string(c.at("xml").as_string()))) {
                    created.insert(n);
                    want.push_back(n);
                }
            }
        }
        std::unordered_set<XML::Node *> wanted(want.begin(), want.end());
        // Drop synced children no longer listed (a kept one waits in limbo).
        std::vector<XML::Node *> gone;
        for (auto c = parent->firstChild(); c; c = c->next()) {
            if (synced_child(*c) && !wanted.count(c)) {
                gone.push_back(c);
            }
        }
        for (auto c : gone) {
            auto k = map.key(c);
            if (k && kept.count(*k)) {
                GC::anchor(c);
                limbo.push_back(c);
            } else {
                map.forget_subtree(c);
            }
            parent->removeChild(c);
        }
        // Place each wanted child after the one before it.
        XML::Node *prev = nullptr;
        for (auto n : want) {
            // The first one goes before the first synced child, so unsynced
            // leaders such as sodipodi:namedview stay where they are.
            XML::Node *at = prev;
            if (!prev) {
                for (auto c = parent->firstChild(); c && !synced_child(*c); c = c->next()) {
                    if (c != n) {
                        at = c;
                    }
                }
            }
            if (n->parent() != parent) {
                if (n->parent()) {
                    GC::anchor(n);
                    n->parent()->removeChild(n);
                    parent->addChild(n, at);
                    GC::release(n);
                } else {
                    parent->addChild(n, at);
                    if (created.count(n)) {
                        GC::release(n); // created here: the parent holds it now
                    }
                }
            } else if (synced_before(n) != prev) {
                parent->changeOrder(n, at);
            }
            prev = n;
        }
    }
};

} // namespace

void apply_patches(XML::Document &xml, SPDocument *doc, NodeMap &map, Observer &observer,
                   std::string const &patches_json)
{
    json::value v = json::parse(patches_json);
    auto const &patches = v.as_array();
    if (patches.empty()) {
        return;
    }
    Observer::Mute mute(observer);
    std::optional<DocumentUndo::ScopedInsensitive> no_undo;
    if (doc) {
        no_undo.emplace(doc);
    }
    Pass pass{xml, map, {}, {}};
    for (auto const &p : patches) {
        auto const &o = p.as_object();
        if (o.at("op").as_string() == "children") {
            for (auto const &c : o.at("children").as_array()) {
                auto const &co = c.as_object();
                if (co.at("kind").as_string() == "keep") {
                    pass.kept.insert(std::string(co.at("key").as_string()));
                }
            }
        }
    }
    for (auto const &p : patches) {
        auto const &o = p.as_object();
        auto node = map.node(std::string(o.at("node").as_string()));
        if (!node) {
            continue;
        }
        if (o.at("op").as_string() == "children") {
            pass.children(node, o.at("children").as_array());
        } else {
            std::string name(o.at("name").as_string());
            if (!synced_attr(name.c_str())) {
                continue;
            }
            auto const &val = o.at("value");
            if (val.is_null()) {
                node->removeAttribute(name.c_str());
            } else {
                node->setAttribute(name.c_str(), std::string(val.as_string()).c_str());
            }
        }
    }
    for (auto n : pass.limbo) {
        if (!n->parent()) {
            map.forget_subtree(n);
        }
        GC::release(n);
    }
}

} // namespace Inkscape::Xtxp
