// SPDX-License-Identifier: GPL-2.0-or-later
#include "xtxp/filter.h"

#include <cstring>

#include "xml/node.h"

namespace Inkscape::Xtxp {

namespace {

/// Prefixes Xmesh binds in fragments (plus svg, its default namespace).
bool known_prefix(char const *name)
{
    char const *colon = std::strchr(name, ':');
    if (!colon) {
        return true;
    }
    std::string prefix(name, colon - name);
    return prefix == "svg" || prefix == "inkscape" || prefix == "sodipodi" || prefix == "xlink" || prefix == "xml";
}

char const *const LOCAL_ATTRS[] = {
    NODE_ATTR,
    "inkscape:version",
    "sodipodi:docname",
    "inkscape:export-filename",
    "inkscape:export-xdpi",
    "inkscape:export-ydpi",
};

} // namespace

bool synced_element(XML::Node const &node)
{
    if (node.type() != XML::NodeType::ELEMENT_NODE) {
        return false;
    }
    char const *name = node.name();
    return name && known_prefix(name) && std::strcmp(name, "sodipodi:namedview") != 0;
}

bool synced_child(XML::Node const &node)
{
    return node.type() == XML::NodeType::TEXT_NODE || synced_element(node);
}

bool synced_attr(char const *name)
{
    if (!name || !known_prefix(name)) {
        return false;
    }
    for (auto local : LOCAL_ATTRS) {
        if (std::strcmp(name, local) == 0) {
            return false;
        }
    }
    return true;
}

std::string xmesh_name(char const *repr_name)
{
    if (std::strncmp(repr_name, "svg:", 4) == 0) {
        return repr_name + 4;
    }
    return repr_name;
}

} // namespace Inkscape::Xtxp
