// Host test: the bytes ais_wl.c sends for keys are what editor::decode and station::term_key read
// (rsh's console keymap, rsh_console_keys). Run by tests/wl/run.sh.
#include <stdio.h>
#include <string.h>
#include <stdint.h>
int ais_wl_key_bytes(uint32_t k, uint32_t m, uint8_t *o);
enum { SH = 1, CT = 2, AL = 4, CAPS = 8 };
static int fails = 0;
static void is(const char *name, uint32_t k, uint32_t m, const char *want, int wlen) {
    uint8_t o[16];
    int n = ais_wl_key_bytes(k, m, o);
    if (n != wlen || memcmp(o, want, (size_t)wlen) != 0) {
        printf("FAIL %s: got", name);
        for (int i = 0; i < n; i++) printf(" %02x", o[i]);
        printf("\n");
        fails++;
    }
}
#define IS(name, k, m, s) is(name, k, m, s, (int)sizeof(s) - 1)
int main(void) {
    IS("a", 30, 0, "a");
    IS("A", 30, SH, "A");
    IS("caps a", 30, CAPS, "A");
    IS("caps shift a", 30, CAPS | SH, "a");
    IS("1 and !", 2, 0, "1");
    IS("!", 2, SH, "!");
    IS("enter", 28, 0, "\r");
    IS("backspace", 14, 0, "\x7f");
    IS("tab", 15, 0, "\t");
    IS("shift tab", 15, SH, "\x1b[Z");
    IS("esc", 1, 0, "\x1b");
    IS("ctrl q", 16, CT, "\x11");
    IS("ctrl c", 46, CT, "\x03");
    IS("ctrl shift c", 46, CT | SH, "\x1b[27;6;99~");
    IS("ctrl shift v", 47, CT | SH, "\x1b[27;6;118~");
    IS("ctrl shift q", 16, CT | SH, "\x1b[27;6;113~");
    IS("ctrl shift o", 24, CT | SH, "\x1b[27;6;111~");
    IS("ctrl shift w", 17, CT | SH, "\x1b[27;6;119~");
    IS("ctrl shift p", 25, CT | SH, "\x1b[27;6;112~");
    IS("ctrl shift x", 45, CT | SH, "\x1b[27;6;120~");
    IS("ctrl shift b", 48, CT | SH, "\x1b[27;6;98~");
    IS("ctrl shift a", 30, CT | SH, "\x01");
    IS("up", 103, 0, "\x1b[A");
    IS("left", 105, 0, "\x1b[D");
    IS("ctrl right", 106, CT, "\x1b[1;5C");
    IS("ctrl shift down", 108, CT | SH, "\x1b[1;6B");
    IS("alt up", 103, AL, "\x1b[1;3A");
    IS("alt shift left", 105, AL | SH, "\x1b[1;4D");
    IS("home", 102, 0, "\x1b[1~");
    IS("end", 107, 0, "\x1b[4~");
    IS("delete", 111, 0, "\x1b[3~");
    IS("pgup", 104, 0, "\x1b[5~");
    IS("shift pgup", 104, SH, "\x1b[5;2~");
    IS("shift pgdn", 109, SH, "\x1b[6;2~");
    IS("f1", 59, 0, "\x1b[[A");
    IS("f12", 88, 0, "\x1b[24~");
    IS("alt x", 45, AL, "\x1bx");
    is("ctrl space", 57, CT, "\0", 1);
    IS("lshift alone", 42, 0, "");
    IS("super alone", 125, 0, "");
    IS("keypad enter", 96, 0, "\r");
    if (fails) { printf("%d failed\n", fails); return 1; }
    printf("keys: all passed\n");
    return 0;
}
