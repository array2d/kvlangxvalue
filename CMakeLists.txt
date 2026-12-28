cmake_minimum_required(VERSION 3.20)
project(kvlangxvalue LANGUAGES C)

option(KVLANG_XVALUE_BUILD_KVI "Build the kvi editor and command-line tools" ON)
set(KVLANG_KVSPACE_INCLUDE_DIRECTORY "" CACHE PATH "KVSpace include directory")
set(KVLANG_KVSPACE_LIB_DIRECTORY "" CACHE PATH "KVSpace library directory")
if(NOT EXISTS "${KVLANG_KVSPACE_INCLUDE_DIRECTORY}/kvspace/kvspace_xvalue.h")
    message(FATAL_ERROR "Set KVLANG_KVSPACE_INCLUDE_DIRECTORY to the KVSpace include directory")
endif()
find_library(KVLANG_KVSPACE_LIBRARY_PATH kvspace REQUIRED
    PATHS "${KVLANG_KVSPACE_LIB_DIRECTORY}" NO_DEFAULT_PATH)

add_library(kvlang_xvalue SHARED src/kvlangxvalue.c)
add_library(kvlangxvalue::kvlang_xvalue ALIAS kvlang_xvalue)
target_compile_features(kvlang_xvalue PUBLIC c_std_11)
target_compile_options(kvlang_xvalue PRIVATE -Werror=implicit-function-declaration)
target_include_directories(kvlang_xvalue PUBLIC
    "$<BUILD_INTERFACE:${PROJECT_SOURCE_DIR}/include>"
    "$<BUILD_INTERFACE:${KVLANG_KVSPACE_INCLUDE_DIRECTORY}>"
    "$<INSTALL_INTERFACE:include>")
target_link_directories(kvlang_xvalue INTERFACE "$<INSTALL_INTERFACE:lib/kvspace>")
target_link_libraries(kvlang_xvalue PUBLIC
    "$<BUILD_INTERFACE:${KVLANG_KVSPACE_LIBRARY_PATH}>"
    "$<INSTALL_INTERFACE:kvspace>")
set_target_properties(kvlang_xvalue PROPERTIES
    LIBRARY_OUTPUT_DIRECTORY "${PROJECT_BINARY_DIR}/lib"
    INSTALL_RPATH "$<IF:$<PLATFORM_ID:Darwin>,@loader_path,$ORIGIN>;$<IF:$<PLATFORM_ID:Darwin>,@loader_path,$ORIGIN>/kvspace")

install(TARGETS kvlang_xvalue EXPORT kvlangxvalueConfig LIBRARY DESTINATION lib)
install(EXPORT kvlangxvalueConfig NAMESPACE kvlangxvalue:: DESTINATION lib/cmake/kvlangxvalue)
install(DIRECTORY include/kvlangxvalue DESTINATION include)

if(KVLANG_XVALUE_BUILD_KVI)
    add_subdirectory(kvi)
endif()

include(CTest)
if(BUILD_TESTING)
    add_subdirectory(tests)
endif()
