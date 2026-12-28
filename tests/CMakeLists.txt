add_compile_options(-UNDEBUG)
foreach(name xvalue codec coord)
    add_executable(test_${name} test_${name}.c)
    target_link_libraries(test_${name} PRIVATE kvlang_xvalue)
    add_test(NAME ${name} COMMAND test_${name})
endforeach()

add_executable(test_header_only test_header_only.c)
add_executable(xvalue_wire_header xvalue_wire_golden.c)
target_compile_definitions(xvalue_wire_header PRIVATE KVLANG_XVALUE_IMPLEMENTATION)
foreach(target test_header_only xvalue_wire_header)
    target_include_directories(${target} PRIVATE
        "${PROJECT_SOURCE_DIR}/include" "${KVLANG_KVSPACE_INCLUDE_DIRECTORY}")
    target_link_libraries(${target} PRIVATE "${KVLANG_KVSPACE_LIBRARY_PATH}")
endforeach()
add_test(NAME header_only COMMAND test_header_only)

add_executable(xvalue_wire_golden xvalue_wire_golden.c)
target_link_libraries(xvalue_wire_golden PRIVATE kvlang_xvalue)
add_test(NAME wire COMMAND sh "${CMAKE_CURRENT_SOURCE_DIR}/compare_wire_golden.sh"
    "$<TARGET_FILE:xvalue_wire_golden>" "$<TARGET_FILE:xvalue_wire_header>")

if(KVLANG_XVALUE_BUILD_KVI)
    find_package(Python3 3.9 REQUIRED COMPONENTS Interpreter)
    add_test(NAME cli COMMAND sh "${CMAKE_CURRENT_SOURCE_DIR}/cli_test.sh"
        "${PROJECT_BINARY_DIR}/bin/kvi" "${CMAKE_CURRENT_BINARY_DIR}/cli_test.shm")
    add_test(NAME terminal COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/terminal.py"
        "${PROJECT_BINARY_DIR}/bin/kvi")
    set_tests_properties(terminal PROPERTIES TIMEOUT 60)
endif()
