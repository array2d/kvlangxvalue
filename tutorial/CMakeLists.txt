cmake_minimum_required(VERSION 3.20)
project(kvlangxvalue_tutorial LANGUAGES C CXX)

find_package(kvlangxvalue CONFIG REQUIRED)
set(CMAKE_CXX_STANDARD 17)

foreach(source 01_basic.c 02_cpp.cpp 05_integrity.c 06_multiprocess.c)
    get_filename_component(example "${source}" NAME_WE)
    add_executable("${example}" "${source}")
    target_link_libraries("${example}" PRIVATE kvlangxvalue::kvlang_xvalue)
endforeach()
