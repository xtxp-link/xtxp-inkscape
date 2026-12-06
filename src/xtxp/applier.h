// SPDX-License-Identifier: GPL-2.0-or-later
/** @file
 * Remote changes into Inkscape's XML tree: what Inkboard's handleChange did
 * for inkboard:change messages, for XTXP patches.
 */
#ifndef INKSCAPE_XTXP_APPLIER_H
#define INKSCAPE_XTXP_APPLIER_H

#include <string>

class SPDocument;

namespace Inkscape::XML {
class Document;
}

namespace Inkscape::Xtxp {

class NodeMap;
class Observer;

/** Applies a JSON array of patches with the observer muted, so they aren't
 *  sent back. With a document, outside its undo history, so Ctrl+Z never
 *  reverts another person's edit. */
void apply_patches(XML::Document &xml, SPDocument *doc, NodeMap &map, Observer &observer,
                   std::string const &patches_json);

} // namespace Inkscape::Xtxp

#endif
