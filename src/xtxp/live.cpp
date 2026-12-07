// SPDX-License-Identifier: GPL-2.0-or-later
#include "xtxp/live.h"

#include <chrono>

#include "xml/node.h"
#include "xtxp/session.h"

namespace Inkscape::Xtxp {

std::int64_t steady_ms()
{
    using namespace std::chrono;
    return duration_cast<milliseconds>(steady_clock::now().time_since_epoch()).count();
}

Throttle::Throttle(std::function<std::int64_t()> now_ms)
    : _now(std::move(now_ms))
{}

bool Throttle::due(XML::Node const *node, std::string const &name)
{
    auto now = _now();
    auto [it, fresh] = _last.try_emplace({node, name}, now);
    if (fresh || now - it->second >= LIVE_INTERVAL_MS) {
        it->second = now;
        return true;
    }
    return false;
}

void live_attr(XML::Node *node, char const *name, std::string const &value)
{
    if (!node) {
        return;
    }
    if (auto s = Session::for_xml(node->document())) {
        s->live_attr(node, name, value);
    }
}

} // namespace Inkscape::Xtxp
