// SPDX-License-Identifier: GPL-2.0-or-later
/** @file
 * Inkscape's edits, as they happen, out to the muppet. The successor of
 * Inkboard's InkboardDocument: the same NodeObserver hooks on the document's
 * XML tree, with each change written as an XTXP local op instead of an
 * inkboard:change message.
 */
#ifndef INKSCAPE_XTXP_OBSERVER_H
#define INKSCAPE_XTXP_OBSERVER_H

#include <string>
#include <vector>

#include "xml/node-observer.h"

namespace Inkscape::Xtxp {

class NodeMap;

/** Where local ops go: the session, or a test's recorder. */
class OpSink
{
public:
    virtual ~OpSink() = default;
    /** Applies a JSON array of local ops; returns the keys of created elements. */
    virtual std::vector<std::string> apply(std::string const &ops_json, std::string const &summary, bool live) = 0;
};

/** The subtree as XML an Xmesh fragment takes: svg: dropped from names,
 *  unshared attributes and children left out. */
std::string fragment_xml(XML::Node const &node);

/** "Changed transform on path12": the pending-change line for an attribute edit. */
std::string attr_summary(XML::Node const &node, char const *name);

class Observer : public XML::NodeObserver
{
public:
    Observer(NodeMap &map, OpSink &sink);
    ~Observer() override;

    void attach(XML::Node *root);
    void detach();

    /** While one exists, changes aren't sent (they're remote ones being applied). Nests. */
    class Mute
    {
    public:
        explicit Mute(Observer &o) : _o(o) { ++_o._muted; }
        ~Mute() { --_o._muted; }
    private:
        Observer &_o;
    };

    bool muted() const { return _muted > 0; }

    void notifyChildAdded(XML::Node &parent, XML::Node &child, XML::Node *prev) override;
    void notifyChildRemoved(XML::Node &parent, XML::Node &child, XML::Node *prev) override;
    void notifyChildOrderChanged(XML::Node &parent, XML::Node &child, XML::Node *old_prev,
                                 XML::Node *new_prev) override;
    void notifyContentChanged(XML::Node &node, Util::ptr_shared old_content,
                              Util::ptr_shared new_content) override;
    void notifyAttributeChanged(XML::Node &node, GQuark name, Util::ptr_shared old_value,
                                Util::ptr_shared new_value) override;

private:
    void send(std::string const &ops_json, std::string const &summary, bool live = false,
              XML::Node *created = nullptr);
    void send_text(XML::Node &text);

    NodeMap &_map;
    OpSink &_sink;
    XML::Node *_root = nullptr;
    int _muted = 0;
};

} // namespace Inkscape::Xtxp

#endif
