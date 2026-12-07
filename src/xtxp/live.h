// SPDX-License-Identifier: GPL-2.0-or-later
/** @file
 * Drags streamed while they happen. Inkscape writes a moved item's
 * transform, or an edited path's d, to the XML only on release; the select
 * and node tools call live_attr with the value as it is mid-drag, and it
 * goes out at most every 50 ms per element and attribute. The release then
 * writes the XML as usual and the observer sends the final value.
 */
#ifndef INKSCAPE_XTXP_LIVE_H
#define INKSCAPE_XTXP_LIVE_H

#include <cstdint>
#include <functional>
#include <map>
#include <string>
#include <utility>

namespace Inkscape::XML {
class Node;
}

namespace Inkscape::Xtxp {

inline constexpr std::int64_t LIVE_INTERVAL_MS = 50;

/** Lets one update through per element and attribute per LIVE_INTERVAL_MS. */
class Throttle
{
public:
    explicit Throttle(std::function<std::int64_t()> now_ms);
    bool due(XML::Node const *node, std::string const &name);

private:
    std::function<std::int64_t()> _now;
    std::map<std::pair<XML::Node const *, std::string>, std::int64_t> _last;
};

std::int64_t steady_ms();

/** The value `name` has on `node` mid-drag. Does nothing unless the node's
 *  document is an open XTXP document. */
void live_attr(XML::Node *node, char const *name, std::string const &value);

} // namespace Inkscape::Xtxp

#endif
