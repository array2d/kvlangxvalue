find_program(CARGO_EXECUTABLE cargo REQUIRED)
file(COPY "${KVLANG_KVSPACE_LIBRARY_PATH}" DESTINATION "${PROJECT_BINARY_DIR}/lib" FOLLOW_SYMLINK_CHAIN)
set(binary "${PROJECT_BINARY_DIR}/bin/kvi")
file(GLOB sources CONFIGURE_DEPENDS src/*.rs "${PROJECT_SOURCE_DIR}/bindings/rust/src/*.rs")
add_custom_command(OUTPUT "${binary}"
    COMMAND ${CMAKE_COMMAND} -E env --unset=MAKEFLAGS --unset=MFLAGS
        "RUSTFLAGS=-L native=$<TARGET_FILE_DIR:kvlang_xvalue> -L native=${KVLANG_KVSPACE_LIB_DIRECTORY}"
        "${CARGO_EXECUTABLE}" build --locked --release
        --target-dir "${CMAKE_CURRENT_BINARY_DIR}/cargo"
        --manifest-path "${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml"
    COMMAND ${CMAKE_COMMAND} -E make_directory "${PROJECT_BINARY_DIR}/bin"
    COMMAND ${CMAKE_COMMAND} -E copy "${CMAKE_CURRENT_BINARY_DIR}/cargo/release/kvi" "${binary}"
    DEPENDS kvlang_xvalue ${sources} Cargo.toml build.rs
        "${PROJECT_SOURCE_DIR}/Cargo.toml" "${PROJECT_SOURCE_DIR}/Cargo.lock"
        "${PROJECT_SOURCE_DIR}/bindings/rust/Cargo.toml"
    VERBATIM)
add_custom_target(kvi ALL DEPENDS "${binary}")
install(PROGRAMS "${binary}" DESTINATION bin)
