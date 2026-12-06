// Links the static library through the C header and drives it once.
#include "../../../src/xtxp/xtxp-core.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(c) do { if (!(c)) { fprintf(stderr, "FAIL %s:%d %s\n", __FILE__, __LINE__, #c); return 1; } } while (0)

int main(int argc, char **argv) {
    char *err = NULL;
    XtxpBridge *b = xtxp_open(argv[1], "xtxp-worker.campey.workers.dev/xtxp-logo@main", &err);
    CHECK(b);
    CHECK(xtxp_is_empty(b) == 1);
    CHECK(xtxp_seed(b, "<svg xmlns=\"http://www.w3.org/2000/svg\"><circle id=\"sun\" r=\"1\"/></svg>") == 0);
    char *svg = xtxp_snapshot(b);
    CHECK(svg && strstr(svg, "data-xtxp-node=\""));
    char *k = strstr(strstr(svg, "<circle"), "data-xtxp-node=\"") + 16;
    char key[64] = {0};
    strncpy(key, k, strchr(k, '"') - k);
    char ops[256];
    snprintf(ops, sizeof ops, "[{\"op\":\"attr\",\"node\":\"%s\",\"name\":\"r\",\"value\":\"5\"}]", key);
    char *keys = xtxp_apply_local(b, ops, "Sun", 0, &err);
    CHECK(keys && strcmp(keys, "[]") == 0);
    char *patches = xtxp_take_patches(b);
    CHECK(patches && strcmp(patches, "[]") == 0);
    CHECK(xtxp_apply_local(b, "not json", "x", 0, &err) == NULL && err);
    char *status = xtxp_status(b);
    CHECK(status && strstr(status, "\"pending\":[\"Sun\"]"));
    xtxp_string_free(svg); xtxp_string_free(keys); xtxp_string_free(patches);
    xtxp_string_free(status); xtxp_string_free(err);
    xtxp_close(b);
    puts("ok");
    return 0;
}
