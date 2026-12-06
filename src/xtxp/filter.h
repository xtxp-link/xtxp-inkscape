// SPDX-License-Identifier: GPL-2.0-or-later
/** @file
 * What of an Inkscape document is shared over XTXP, and what stays local.
 */
#ifndef INKSCAPE_XTXP_FILTER_H
#define INKSCAPE_XTXP_FILTER_H

#include <string>

namespace Inkscape::XML {
class Node;
}

namespace Inkscape::Xtxp {

/** The attribute every element carries in XML coming from the muppet. */
inline constexpr char const *NODE_ATTR = "data-xtxp-node";

/** An element that's shared: not Inkscape's view state (sodipodi:namedview)
 *  and in a namespace Xmesh knows a prefix for. */
bool synced_element(XML::Node const &node);

/** A child that's shared: a synced element or a text node. */
bool synced_child(XML::Node const &node);

/** An attribute that's shared: not Inkscape's bookkeeping, not our own key,
 *  and with a prefix Xmesh knows. */
bool synced_attr(char const *name);

/** The element name as Xmesh fragments want it: svg:rect → rect. */
std::string xmesh_name(char const *repr_name);

} // namespace Inkscape::Xtxp

#endif
