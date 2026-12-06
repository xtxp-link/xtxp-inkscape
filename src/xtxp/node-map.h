// SPDX-License-Identifier: GPL-2.0-or-later
/** @file
 * Which Inkscape XML node is which shared element: Inkboard's KeyNodeTable,
 * keyed by Xmesh node id ("client:clock") instead of Jabber-based keys.
 */
#ifndef INKSCAPE_XTXP_NODE_MAP_H
#define INKSCAPE_XTXP_NODE_MAP_H

#include <string>
#include <unordered_map>
#include <vector>

namespace Inkscape::XML {
class Node;
}

namespace Inkscape::Xtxp {

class NodeMap
{
public:
    void put(XML::Node *node, std::string const &key);
    std::string const *key(XML::Node const *node) const;
    XML::Node *node(std::string const &key) const;
    /** Forgets the node and every node under it. */
    void forget_subtree(XML::Node *node);
    /** Maps `keys` onto the synced elements of `node`'s subtree, in document order. */
    void put_subtree(XML::Node *node, std::vector<std::string> const &keys);
    /** Maps every element marked with NODE_ATTR under `node` and removes the mark. */
    void adopt_marked(XML::Node *node);
    /** The nearest synced, mapped element before `node` among its siblings. */
    std::string const *key_before(XML::Node const *node) const;
    std::size_t size() const { return _by_node.size(); }

private:
    std::unordered_map<XML::Node const *, std::string> _by_node;
    std::unordered_map<std::string, XML::Node *> _by_key;
};

} // namespace Inkscape::Xtxp

#endif
