// Gives Rune the XComponent surface, its touches and its frames. Every callback runs on the
// thread that owns the interface.
#include <ace/xcomponent/native_interface_xcomponent.h>
#include <cstdlib>
#include <hilog/log.h>
#include <napi/native_api.h>
#include <native_buffer/native_buffer.h>
#include <native_window/external_window.h>
#include <poll.h>
#include <string>
#include <sys/mman.h>
#include <unistd.h>

extern "C" {
bool rune_ohos_surface(uint32_t width, uint32_t height, float scale, bool dark);
void rune_ohos_touch(uint64_t id, uint32_t phase, float x, float y, double time);
void rune_ohos_frame(bool (*present)(const uint8_t *bgra, uint32_t width, uint32_t height));
void rune_ohos_take_dialog(void (*show)(uint64_t id, bool folder, bool multiple, const char *extensions, size_t length));
void rune_ohos_answer_dialog(uint64_t id, const char *paths, size_t length);
}

namespace {
OHNativeWindow *g_window = nullptr;
float g_scale = 1;
bool g_dark = false;
napi_env g_env = nullptr;
napi_ref g_choose = nullptr;

std::string Text(napi_env env, napi_value value)
{
    size_t length = 0;
    napi_get_value_string_utf8(env, value, nullptr, 0, &length);
    std::string text(length + 1, '\0');
    napi_get_value_string_utf8(env, value, &text[0], text.size(), &length);
    text.resize(length);
    return text;
}

void ShowDialog(uint64_t id, bool folder, bool multiple, const char *extensions, size_t length)
{
    napi_handle_scope scope = nullptr;
    napi_open_handle_scope(g_env, &scope);
    napi_value choose = nullptr;
    napi_value global = nullptr;
    napi_value args[4] = {nullptr, nullptr, nullptr, nullptr};
    napi_get_reference_value(g_env, g_choose, &choose);
    napi_get_undefined(g_env, &global);
    napi_create_double(g_env, static_cast<double>(id), &args[0]);
    napi_get_boolean(g_env, folder, &args[1]);
    napi_get_boolean(g_env, multiple, &args[2]);
    napi_create_string_utf8(g_env, extensions, length, &args[3]);
    if (napi_call_function(g_env, global, choose, 4, args, nullptr) != napi_ok) {
        rune_ohos_answer_dialog(id, "", 0);
    }
    napi_close_handle_scope(g_env, scope);
}

bool Present(const uint8_t *bgra, uint32_t width, uint32_t height)
{
    OHNativeWindowBuffer *buffer = nullptr;
    int fence = -1;
    if (!g_window || OH_NativeWindow_NativeWindowRequestBuffer(g_window, &buffer, &fence) != 0 || !buffer) {
        return false;
    }
    if (fence >= 0) {
        pollfd ready = {fence, POLLIN, 0};
        poll(&ready, 1, 100);
        close(fence);
    }
    BufferHandle *handle = OH_NativeWindow_GetBufferHandleFromNative(buffer);
    void *pixels = MAP_FAILED;
    if (handle && handle->width >= static_cast<int32_t>(width) && handle->height >= static_cast<int32_t>(height)) {
        pixels = mmap(nullptr, handle->size, PROT_READ | PROT_WRITE, MAP_SHARED, handle->fd, 0);
    }
    if (pixels == MAP_FAILED) {
        OH_NativeWindow_NativeWindowAbortBuffer(g_window, buffer);
        return false;
    }
    for (uint32_t y = 0; y < height; y++) {
        const uint8_t *from = bgra + static_cast<size_t>(y) * width * 4;
        uint8_t *to = static_cast<uint8_t *>(pixels) + static_cast<size_t>(y) * handle->stride;
        for (uint32_t x = 0; x < width; x++, from += 4, to += 4) {
            to[0] = from[2];
            to[1] = from[1];
            to[2] = from[0];
            to[3] = 255;
        }
    }
    munmap(pixels, handle->size);
    Region all = {nullptr, 0};
    return OH_NativeWindow_NativeWindowFlushBuffer(g_window, buffer, -1, all) == 0;
}

void OnSurface(OH_NativeXComponent *component, void *window)
{
    uint64_t width = 0;
    uint64_t height = 0;
    OH_NativeXComponent_GetXComponentSize(component, window, &width, &height);
    g_window = static_cast<OHNativeWindow *>(window);
    OH_NativeWindow_NativeWindowHandleOpt(g_window, SET_BUFFER_GEOMETRY, static_cast<int32_t>(width),
        static_cast<int32_t>(height));
    OH_NativeWindow_NativeWindowHandleOpt(g_window, SET_FORMAT, NATIVEBUFFER_PIXEL_FMT_RGBA_8888);
    OH_NativeWindow_NativeWindowHandleOpt(g_window, SET_USAGE,
        static_cast<uint64_t>(NATIVEBUFFER_USAGE_CPU_READ | NATIVEBUFFER_USAGE_CPU_WRITE | NATIVEBUFFER_USAGE_MEM_DMA));
    bool open = rune_ohos_surface(width, height, g_scale, g_dark);
    OH_LOG_Print(LOG_APP, LOG_INFO, 0, "Girabrani", "surface %{public}dx%{public}d open=%{public}d",
        static_cast<int>(width), static_cast<int>(height), open);
}

void OnSurfaceDestroyed(OH_NativeXComponent *, void *)
{
    g_window = nullptr;
}

void OnTouch(OH_NativeXComponent *component, void *window)
{
    OH_NativeXComponent_TouchEvent event;
    if (OH_NativeXComponent_GetTouchEvent(component, window, &event) != 0) {
        return;
    }
    double time = static_cast<double>(event.timeStamp) / 1e9;
    if (event.type != OH_NATIVEXCOMPONENT_MOVE) {
        rune_ohos_touch(event.id, event.type, event.x, event.y, time);
        return;
    }
    for (uint32_t i = 0; i < event.numPoints; i++) {
        const auto &point = event.touchPoints[i];
        rune_ohos_touch(point.id, OH_NATIVEXCOMPONENT_MOVE, point.x, point.y, time);
    }
}

void OnFrame(OH_NativeXComponent *, uint64_t, uint64_t)
{
    if (g_window) {
        rune_ohos_frame(Present);
        if (g_choose) {
            rune_ohos_take_dialog(ShowDialog);
        }
    }
}

OH_NativeXComponent_Callback g_callbacks = {OnSurface, OnSurface, OnSurfaceDestroyed, OnTouch};

// configure(filesDir, density, dark, choose), before the XComponent shows.
napi_value Configure(napi_env env, napi_callback_info info)
{
    size_t count = 4;
    napi_value args[4] = {nullptr, nullptr, nullptr, nullptr};
    napi_get_cb_info(env, info, &count, args, nullptr, nullptr);
    std::string files = Text(env, args[0]);
    double scale = 1;
    napi_get_value_double(env, args[1], &scale);
    g_scale = static_cast<float>(scale);
    napi_get_value_bool(env, args[2], &g_dark);
    setenv("HOME", files.c_str(), 1);
    setenv("RUNE_PREFS_DIR", files.c_str(), 1);
    g_env = env;
    if (g_choose) {
        napi_delete_reference(env, g_choose);
    }
    napi_create_reference(env, args[3], 1, &g_choose);
    return nullptr;
}

// chosen(id, paths): the files picked for dialog `id`, one path per line.
napi_value Chosen(napi_env env, napi_callback_info info)
{
    size_t count = 2;
    napi_value args[2] = {nullptr, nullptr};
    napi_get_cb_info(env, info, &count, args, nullptr, nullptr);
    double id = 0;
    napi_get_value_double(env, args[0], &id);
    std::string paths = Text(env, args[1]);
    rune_ohos_answer_dialog(static_cast<uint64_t>(id), paths.data(), paths.size());
    return nullptr;
}

napi_value Init(napi_env env, napi_value exports)
{
    napi_property_descriptor functions[] = {
        {"configure", nullptr, Configure, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"chosen", nullptr, Chosen, nullptr, nullptr, nullptr, napi_default, nullptr},
    };
    napi_define_properties(env, exports, 2, functions);
    napi_value instance = nullptr;
    OH_NativeXComponent *component = nullptr;
    if (napi_get_named_property(env, exports, OH_NATIVE_XCOMPONENT_OBJ, &instance) == napi_ok &&
        napi_unwrap(env, instance, reinterpret_cast<void **>(&component)) == napi_ok && component) {
        OH_NativeXComponent_RegisterCallback(component, &g_callbacks);
        OH_NativeXComponent_RegisterOnFrameCallback(component, OnFrame);
    }
    return exports;
}

napi_module g_module = {1, 0, nullptr, Init, "entry", nullptr, {nullptr}};
} // namespace

extern "C" __attribute__((constructor)) void RegisterEntryModule()
{
    napi_module_register(&g_module);
}
