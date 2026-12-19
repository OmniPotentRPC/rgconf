# Copyright 2023--present rgconf developers
cmake_minimum_required(VERSION 3.20)
project(rgconf_nanobind LANGUAGES CXX)

include(GNUInstallDirs)

find_package(Python 3.8 COMPONENTS Interpreter Development.Module)
find_package(nanobind CONFIG)
if(nanobind_FOUND)
    if(NOT Python_FOUND)
        message(FATAL_ERROR "nanobind was found but Python Development.Module was not")
    endif()
    find_library(RGCONF_C_ABI NAMES rgconf_c_abi.dll rgconf_c_abi REQUIRED)
    nanobind_add_module(_core bind/ext.cpp)
    target_compile_features(_core PRIVATE cxx_std_17)
    target_include_directories(_core PRIVATE ${CMAKE_SOURCE_DIR}/include)
    target_link_libraries(_core PRIVATE ${RGCONF_C_ABI})
    get_filename_component(_rgconf_libdir "${RGCONF_C_ABI}" DIRECTORY)
    set_target_properties(_core PROPERTIES
        BUILD_RPATH "${_rgconf_libdir}"
        INSTALL_RPATH "$ORIGIN;${CMAKE_INSTALL_PREFIX}/${CMAKE_INSTALL_LIBDIR}")
    install(TARGETS _core
        LIBRARY DESTINATION ${CMAKE_INSTALL_LIBDIR}
        RUNTIME DESTINATION ${CMAKE_INSTALL_LIBDIR})
else()
    message(STATUS "nanobind not found; not building _core")
endif()
