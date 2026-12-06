// SPDX-License-Identifier: GPL-2.0-or-later
/** @file
 * Inkboard XTXP edition: the observer, node map, applier and throttle,
 * against plain XML documents and the real muppet.
 */
#include <gtest/gtest.h>
#include <glib.h>
#include <string>
#include <vector>

#include "gc-anchored.h"
#include "xml/document.h"
#include "xml/node.h"
#include "xml/repr.h"
#include "xtxp/applier.h"
#include "xtxp/filter.h"
#include "xtxp/json.h"
#include "xtxp/live.h"
#include "xtxp/node-map.h"
#include "xtxp/observer.h"
#include "xtxp/xtxp-core.h"

using namespace Inkscape;
using namespace Inkscape::Xtxp;
namespace json = boost::json;

namespace {

/// Records what would be sent, and hands out keys for created elements.
struct Recorder : OpSink
{
    std::vector<json::value> ops;
    std::vector<std::string> summaries;
    std::vector<bool> live;
    int next_key = 100;

    std::vector<std::string> apply(std::string const &ops_json, std::string const &summary, bool l) override
    {
        std::vector<std::string> keys;
        auto const parsed = json::parse(ops_json);
        for (auto const &op : parsed.as_array()) {
            ops.push_back(op);
            summaries.push_back(summary);
            live.push_back(l);
            auto kind = op.as_object().at("op").as_string();
            if (kind == "insert" || kind == "move") {
                for (int i = 0; i < 8; ++i) {
                    keys.push_back("9:" + std::to_string(next_key++));
                }
            }
        }
        return keys;
    }
    json::object const &last() const { return ops.back().as_object(); }
};

char const *MARKED = R"(<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd" data-xtxp-node="1:0">)"
                     R"(<sodipodi:namedview id="nv" inkscape:zoom="1"/>)"
                     R"(<g id="sky" data-xtxp-node="1:1"><circle id="sun" r="10" data-xtxp-node="1:2"/></g>)"
                     R"(<g id="ground" data-xtxp-node="1:3"><rect id="field" data-xtxp-node="1:4"/>grass<rect id="house" data-xtxp-node="1:5"/></g>)"
                     R"(</svg>)";

struct Fixture : ::testing::Test
{
    XML::Document *doc = nullptr;
    NodeMap map;
    Recorder sink;
    Observer obs{map, sink};

    void SetUp() override
    {
        doc = sp_repr_read_mem(MARKED, std::strlen(MARKED), SP_SVG_NS_URI);
        ASSERT_TRUE(doc);
        map.adopt_marked(doc->root());
        obs.attach(doc->root());
    }
    void TearDown() override
    {
        obs.detach();
        GC::release(doc);
    }
    XML::Node *byid(char const *id) { return find(doc->root(), id); }
    static XML::Node *find(XML::Node *n, char const *id)
    {
        if (n->attribute("id") && std::strcmp(n->attribute("id"), id) == 0) {
            return n;
        }
        for (auto c = n->firstChild(); c; c = c->next()) {
            if (auto f = find(c, id)) {
                return f;
            }
        }
        return nullptr;
    }
    void apply(std::string const &patches) { apply_patches(*doc, nullptr, map, obs, patches); }
};

} // namespace

TEST_F(Fixture, LoadMapsAndStripsKeys)
{
    EXPECT_EQ(*map.key(byid("sun")), "1:2");
    EXPECT_EQ(map.node("1:5"), byid("house"));
    EXPECT_EQ(byid("sun")->attribute(NODE_ATTR), nullptr);
    EXPECT_EQ(map.key(byid("nv")), nullptr);
}

TEST_F(Fixture, AttrChangeSendsAttr)
{
    byid("sun")->setAttribute("r", "4");
    auto const &op = sink.last();
    EXPECT_EQ(op.at("op").as_string(), "attr");
    EXPECT_EQ(op.at("node").as_string(), "1:2");
    EXPECT_EQ(op.at("name").as_string(), "r");
    EXPECT_EQ(op.at("value").as_string(), "4");
    EXPECT_EQ(sink.summaries.back(), "Changed r on sun");
    byid("sun")->removeAttribute("r");
    EXPECT_TRUE(sink.last().at("value").is_null());
}

TEST_F(Fixture, NewRectSendsInsertAndMapsKeys)
{
    auto rect = doc->createElement("svg:rect");
    rect->setAttribute("id", "shed");
    auto g = doc->createElement("svg:g");
    rect->appendChild(g);
    GC::release(g);
    byid("ground")->appendChild(rect);
    GC::release(rect);
    auto const &op = sink.last();
    EXPECT_EQ(op.at("op").as_string(), "insert");
    EXPECT_EQ(op.at("parent").as_string(), "1:3");
    EXPECT_EQ(op.at("after").as_string(), "1:5");
    EXPECT_EQ(op.at("xml").as_string(), R"(<rect id="shed"><g></g></rect>)");
    EXPECT_EQ(*map.key(rect), "9:100");
    EXPECT_EQ(*map.key(g), "9:101");
}

TEST_F(Fixture, IndexCountsOnlyMappedSiblings)
{
    // namedview comes first in svg; an insert at the front of svg's synced
    // children says "after nothing", and one after sky says after sky.
    auto r = doc->createElement("svg:rect");
    doc->root()->addChild(r, byid("nv"));
    GC::release(r);
    EXPECT_TRUE(sink.last().at("after").is_null());
    auto r2 = doc->createElement("svg:rect");
    doc->root()->addChild(r2, byid("sky"));
    GC::release(r2);
    EXPECT_EQ(sink.last().at("after").as_string(), "1:1");
}

TEST_F(Fixture, MutedChangesSendNothing)
{
    {
        Observer::Mute m(obs);
        byid("sun")->setAttribute("r", "1");
    }
    EXPECT_TRUE(sink.ops.empty());
}

TEST_F(Fixture, IgnoresInkscapeBookkeeping)
{
    doc->root()->setAttribute("inkscape:version", "1.4");
    doc->root()->setAttribute("sodipodi:docname", "x.svg");
    byid("nv")->setAttribute("inkscape:zoom", "2");
    auto c = doc->createElement("inkscape:grid");
    byid("nv")->appendChild(c);
    GC::release(c);
    EXPECT_TRUE(sink.ops.empty());
}

TEST_F(Fixture, RemoveAndTextAndReorder)
{
    auto field = byid("field");
    // "grass" sits after field: editing it says text after field.
    field->next()->setContent("moss");
    EXPECT_EQ(sink.last().at("op").as_string(), "text");
    EXPECT_EQ(sink.last().at("after").as_string(), "1:4");
    EXPECT_EQ(sink.last().at("value").as_string(), "moss");
    byid("ground")->changeOrder(byid("house"), nullptr);
    EXPECT_EQ(sink.last().at("op").as_string(), "move");
    EXPECT_EQ(*map.key(byid("house")), "9:100") << "moved subtree takes the new keys";
    byid("ground")->removeChild(field);
    EXPECT_EQ(sink.last().at("op").as_string(), "remove");
    EXPECT_EQ(sink.last().at("node").as_string(), "1:4");
    EXPECT_EQ(map.node("1:4"), nullptr);
}

TEST_F(Fixture, ChildrenPatchInsertsAndOrders)
{
    apply(R"([{"op":"children","node":"1:1","children":[
        {"kind":"new","xml":"<rect xmlns=\"http://www.w3.org/2000/svg\" id=\"kite\" data-xtxp-node=\"2:7\"/>"},
        {"kind":"keep","key":"1:2"}]}])");
    auto sky = byid("sky");
    ASSERT_STREQ(sky->firstChild()->attribute("id"), "kite");
    EXPECT_EQ(sky->firstChild()->attribute(NODE_ATTR), nullptr);
    EXPECT_EQ(sky->firstChild()->attribute("xmlns"), nullptr);
    EXPECT_EQ(*map.key(sky->firstChild()), "2:7");
    EXPECT_STREQ(sky->firstChild()->next()->attribute("id"), "sun");
    EXPECT_TRUE(sink.ops.empty()) << "remote changes aren't sent back";
}

TEST_F(Fixture, RemovedNodeIsDeletedAndForgotten)
{
    apply(R"([{"op":"children","node":"1:3","children":[{"kind":"text","value":"grass"},{"kind":"keep","key":"1:5"}]}])");
    EXPECT_EQ(byid("field"), nullptr);
    EXPECT_EQ(map.node("1:4"), nullptr);
    auto ground = byid("ground");
    EXPECT_STREQ(ground->firstChild()->content(), "grass");
    EXPECT_STREQ(ground->firstChild()->next()->attribute("id"), "house");
}

TEST_F(Fixture, CrossParentMoveKeepsNode)
{
    auto house = byid("house");
    apply(R"([{"op":"children","node":"1:1","children":[{"kind":"keep","key":"1:2"},{"kind":"keep","key":"1:5"}]},
              {"op":"children","node":"1:3","children":[{"kind":"keep","key":"1:4"},{"kind":"text","value":"grass"}]}])");
    EXPECT_EQ(byid("house"), house);
    EXPECT_EQ(house->parent(), byid("sky"));
    EXPECT_EQ(map.node("1:5"), house);
}

TEST_F(Fixture, NamedviewSurvivesChildrenPatch)
{
    apply(R"([{"op":"children","node":"1:0","children":[{"kind":"keep","key":"1:3"},{"kind":"keep","key":"1:1"}]}])");
    EXPECT_NE(byid("nv"), nullptr);
    EXPECT_EQ(byid("nv")->parent(), doc->root());
    EXPECT_STREQ(byid("ground")->next()->attribute("id"), "sky");
}

TEST_F(Fixture, AttrPatch)
{
    apply(R"([{"op":"attr","node":"1:2","name":"r","value":"3"},{"op":"attr","node":"1:4","name":"id","value":null}])");
    EXPECT_STREQ(byid("sun")->attribute("r"), "3");
    EXPECT_EQ(map.node("1:4")->attribute("id"), nullptr);
    EXPECT_TRUE(sink.ops.empty());
}

TEST(XtxpThrottle, LetsOneThroughPer50ms)
{
    std::int64_t now = 1000;
    Throttle t([&] { return now; });
    XML::Node const *a = reinterpret_cast<XML::Node const *>(0x10);
    EXPECT_TRUE(t.due(a, "transform"));
    now += 20;
    EXPECT_FALSE(t.due(a, "transform"));
    EXPECT_TRUE(t.due(a, "d")) << "per attribute";
    now += 30;
    EXPECT_TRUE(t.due(a, "transform"));
}

/// The real muppet: Inkscape's edits land in its session.
struct BridgeSink : OpSink
{
    XtxpBridge *b;
    std::vector<std::string> apply(std::string const &ops_json, std::string const &summary, bool live) override
    {
        char *err = nullptr;
        char *keys = xtxp_apply_local(b, ops_json.c_str(), summary.c_str(), live, &err);
        EXPECT_TRUE(keys) << (err ? err : "");
        std::vector<std::string> out;
        if (keys) {
            auto const parsed = json::parse(keys);
            for (auto const &k : parsed.as_array()) {
                out.emplace_back(k.as_string());
            }
        }
        xtxp_string_free(keys);
        return out;
    }
};

TEST(XtxpMuppet, EditsReachTheSession)
{
    gchar *dir = g_dir_make_tmp("xtxp-test-XXXXXX", nullptr);
    char *err = nullptr;
    XtxpBridge *b = xtxp_open(dir, "xtxp-worker.campey.workers.dev/xtxp-logo@main", &err);
    ASSERT_TRUE(b) << (err ? err : "");
    ASSERT_EQ(xtxp_seed(b, R"(<svg xmlns="http://www.w3.org/2000/svg"><g id="sky"><circle id="sun" r="1"/></g></svg>)"), 0);
    char *svg = xtxp_snapshot(b);
    XML::Document *doc = sp_repr_read_mem(svg, std::strlen(svg), SP_SVG_NS_URI);
    xtxp_string_free(svg);
    NodeMap map;
    map.adopt_marked(doc->root());
    BridgeSink sink;
    sink.b = b;
    Observer obs(map, sink);
    obs.attach(doc->root());

    auto sky = doc->root()->firstChild();
    sky->firstChild()->setAttribute("r", "5");
    auto rect = doc->createElement("svg:rect");
    rect->setAttribute("id", "kite");
    sky->appendChild(rect);
    GC::release(rect);
    ASSERT_TRUE(map.key(rect));

    svg = xtxp_snapshot(b);
    std::string s = svg;
    xtxp_string_free(svg);
    EXPECT_NE(s.find("r=\"5\""), std::string::npos) << s;
    EXPECT_NE(s.find("data-xtxp-node=\"" + *map.key(rect) + "\" id=\"kite\""), std::string::npos) << s;
    char *patches = xtxp_take_patches(b);
    EXPECT_STREQ(patches, "[]") << "own edits don't come back";
    xtxp_string_free(patches);

    obs.detach();
    GC::release(doc);
    xtxp_close(b);
    g_free(dir);
}
