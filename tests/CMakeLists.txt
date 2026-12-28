add_compile_options(-UNDEBUG)
foreach(name xvalue codec coord)
    add_executable(test_${name} test_${name}.c)
    target_link_libraries(test_${name} PRIVATE kvlang_xvalue)
    add_test(NAME ${name} COMMAND test_${name})
endforeach()

add_executable(test_header_only test_header_only.c)
target_include_directories(test_header_only PRIVATE
    "${PROJECT_SOURCE_DIR}/include" "${KVLANG_KVSPACE_INCLUDE_DIRECTORY}")
target_link_libraries(test_header_only PRIVATE "${KVLANG_KVSPACE_LIBRARY_PATH}")
add_test(NAME header_only COMMAND test_header_only)

add_executable(xvalue_wire_golden xvalue_wire_golden.c)
target_link_libraries(xvalue_wire_golden PRIVATE kvlang_xvalue)
add_test(NAME wire COMMAND xvalue_wire_golden)

if(KVLANG_XVALUE_BUILD_KVI)
    add_test(NAME cli COMMAND sh "${CMAKE_CURRENT_SOURCE_DIR}/cli_test.sh"
        "${PROJECT_BINARY_DIR}/bin/kvi" "${CMAKE_CURRENT_BINARY_DIR}/cli_test.shm")
endif()
