cmake_minimum_required(VERSION 3.5.0)
project(girabrani)

add_library(girabrani_ui SHARED IMPORTED)
set_target_properties(girabrani_ui PROPERTIES
    IMPORTED_LOCATION ${CMAKE_CURRENT_SOURCE_DIR}/../../../libs/${OHOS_ARCH}/libgirabrani_ui.so
    IMPORTED_NO_SONAME TRUE)
add_library(entry SHARED host.cpp)
target_link_libraries(entry PUBLIC girabrani_ui ace_napi.z ace_ndk.z native_window hilog_ndk.z)
