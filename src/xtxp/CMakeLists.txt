# SPDX-License-Identifier: GPL-2.0-or-later
# Inkboard XTXP edition: the module, and the muppet as a static library.

set(xtxp_SRC
    actions.cpp
    applier.cpp
    bar.cpp
    filter.cpp
    json.cpp
    live.cpp
    node-map.cpp
    observer.cpp
    session.cpp

    actions.h
    applier.h
    bar.h
    filter.h
    json.h
    live.h
    node-map.h
    observer.h
    session.h
    xtxp-core.h
)

add_inkscape_source("${xtxp_SRC}")

# The Rust muppet (xtxp-inkscape rust/), built by scripts/build.sh.
set(XTXP_CORE_LIB "" CACHE FILEPATH "Path to libxtxp_inkscape_core.a")
if(NOT XTXP_CORE_LIB)
    message(FATAL_ERROR "XTXP_CORE_LIB is not set: build rust/ first (scripts/build.sh does)")
endif()
set(XTXP_LINK_LIBS "${XTXP_CORE_LIB}")
if(APPLE)
    list(APPEND XTXP_LINK_LIBS "-framework Security" "-framework CoreFoundation")
elseif(UNIX)
    list(APPEND XTXP_LINK_LIBS dl pthread m)
endif()
set(XTXP_LINK_LIBS "${XTXP_LINK_LIBS}" CACHE INTERNAL "")
