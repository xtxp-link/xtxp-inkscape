// SPDX-License-Identifier: GPL-2.0-or-later
#include "xtxp/node-map.h"

#include "xml/node.h"
#include "xtxp/filter.h"

namespace Inkscape::Xtxp {

void NodeMap::put(XML::Node *node, std::string const &key)
{
    if (auto old = _by_node.find(node); old != _by_node.end()) {
        _by_key.erase(old->second);
    }
    _by_node[node] = key;
    _by_key[key] = node;
}

std::string const *NodeMap::key(XML::Node const *node) const
{
    auto it = _by_node.find(node);
    return it == _by_node.end() ? nullptr : &it->second;
}

XML::Node *NodeMap::node(std::string const &key) const
{
    auto it = _by_key.find(key);
    return it == _by_key.end() ? nullptr : it->second;
}

void NodeMap::forget_subtree(XML::Node *node)
{
    if (auto it = _by_node.find(node); it != _by_node.end()) {
        _by_key.erase(it->second);
        _by_node.erase(it);
    }
    for (auto c = node->firstChild(); c; c = c->next()) {
        forget_subtree(c);
    }
}

namespace {
void synced_elements(XML::Node *node, std::vector<XML::Node *> &out)
{
    if (!synced_element(*node)) {
        return;
    }
    out.push_back(node);
    for (auto c = node->firstChild(); c; c = c->next()) {
        synced_elements(c, out);
    }
}
} // namespace

void NodeMap::put_subtree(XML::Node *node, std::vector<std::string> const &keys)
{
    std::vector<XML::Node *> nodes;
    synced_elements(node, nodes);
    for (std::size_t i = 0; i < nodes.size() && i < keys.size(); ++i) {
        put(nodes[i], keys[i]);
    }
}

void NodeMap::adopt_marked(XML::Node *node)
{
    if (node->type() == XML::NodeType::ELEMENT_NODE) {
        if (char const *k = node->attribute(NODE_ATTR)) {
            put(node, k);
            node->removeAttribute(NODE_ATTR);
        }
    }
    for (auto c = node->firstChild(); c; c = c->next()) {
        adopt_marked(c);
    }
}

std::string const *NodeMap::key_before(XML::Node const *node) const
{
    for (auto p = node->prev(); p; p = p->prev()) {
        if (synced_element(*p)) {
            if (auto k = key(p)) {
                return k;
            }
        }
    }
    return nullptr;
}

} // namespace Inkscape::Xtxp
