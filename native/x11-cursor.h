// Blood 0.0.21 implements blood_ui_set_cursor for Wayland and headless
// windows only. Compile this shim in shell_linux.c's translation unit so
// the XCB connection stays under the host table's normal lifetime guard.
#define UI_LINUX_SHELL_UNITY 1
#include "shell_linux.h"

#if UI_LINUX_HAS_SHELL
static UiHostTable g_shells;
uint64_t testudo_host_set_cursor(uint64_t host, uint32_t kind);

uint64_t blood_ui_set_cursor(uint64_t host, uint32_t kind) {
    if (testudo_host_set_cursor(host, kind)) return 1;
    UI_HOST_BORROW(LinuxShell, s, &g_shells, host);
    if (!s || s->dead || s->kind != UI_SURFACE_XCB || !s->xcb || !s->xwin) return 0;

    // Standard X cursor font: left_ptr, hand2, xterm, horizontal/vertical resize.
    static const uint16_t glyphs[] = {68, 60, 152, 108, 116};
    if (kind >= sizeof glyphs / sizeof glyphs[0]) return 0;
    xcb_connection_t *c = s->xcb;
    xcb_font_t font = xcb_generate_id(c);
    xcb_cursor_t cursor = xcb_generate_id(c);
    uint16_t glyph = glyphs[kind];
    xcb_open_font(c, font, 6, "cursor");
    xcb_create_glyph_cursor(c, cursor, font, font, glyph, glyph + 1,
                            0, 0, 0, UINT16_MAX, UINT16_MAX, UINT16_MAX);
    xcb_close_font(c, font);
    xcb_change_window_attributes(c, s->xwin, XCB_CW_CURSOR, &cursor);
    xcb_free_cursor(c, cursor); // The window holds its own reference.
    return xcb_flush(c) > 0;
}
#define blood_ui_set_cursor testudo_host_set_cursor
#endif
