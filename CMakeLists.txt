cmake_minimum_required(VERSION 3.24)
project(obs-autoconfig VERSION 1.0.1 LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreadedDLL")

set(OBS_DEPS_DIR "${CMAKE_SOURCE_DIR}/.deps/obs" CACHE PATH "OBS 33 headers and import libs")
set(QT6_DEPS_DIR "${CMAKE_SOURCE_DIR}/.deps/qt6" CACHE PATH "OBS Qt6 6.11.1 directory")
set(RUST_STATIC_LIB "${CMAKE_SOURCE_DIR}/target/x86_64-pc-windows-msvc/release/obs_autoconfig_ffi.lib" CACHE FILEPATH "Rust staticlib")

# Qt6 (Core, Gui, Widgets only — zero Qt6Svg.dll!)
list(APPEND CMAKE_PREFIX_PATH "${QT6_DEPS_DIR}")
find_package(Qt6 REQUIRED COMPONENTS Core Gui Widgets)
set(CMAKE_AUTOMOC ON)

add_library(obs-autoconfig MODULE
    ui/HardwareProbe.cpp
    ui/BenchmarkRunner.cpp
    ui/ProfileApplier.cpp
    ui/AutoConfigDialog.cpp
    ui/module_entry.cpp
)

target_include_directories(obs-autoconfig PRIVATE
    "${CMAKE_SOURCE_DIR}/include"
    "${CMAKE_SOURCE_DIR}/ui"
    "${OBS_DEPS_DIR}/include"
)

if(MSVC)
    target_compile_options(obs-autoconfig PRIVATE /W3 /permissive- /utf-8 /EHsc)
    target_link_options(obs-autoconfig PRIVATE
        /NODEFAULTLIB:LIBCMT
        /NODEFAULTLIB:LIBCMTD
    )
endif()

target_link_libraries(obs-autoconfig PRIVATE
    "${RUST_STATIC_LIB}"
    "${OBS_DEPS_DIR}/lib/obs.lib"
    "${OBS_DEPS_DIR}/lib/obs-frontend-api.lib"
    Qt6::Core
    Qt6::Gui
    Qt6::Widgets
    dxgi
    winhttp
    ws2_32
    userenv
    bcrypt
    ntdll
    advapi32
    gdi32
    shell32
    synchronization
)

set_target_properties(obs-autoconfig PROPERTIES
    OUTPUT_NAME "obs-autoconfig"
    PREFIX ""
)
