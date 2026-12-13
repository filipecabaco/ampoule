/* The built-in terminal description behind include/compat/aos_term.h: xterm's capabilities in
 * ncurses' termcap and terminfo interfaces, for prim_tty. No terminfo database is read. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "../include/compat/aos_term.h"

struct winsz {
    uint16_t row, col, xpixel, ypixel;
};
__attribute__((import_module("ampoule_os"), import_name("winsize")))
int32_t __aos_winsize(int32_t fd, struct winsz *ws);

/* name (terminfo), code (termcap), full name, value. */
#define AOS_BOOLS(X)                                   \
    X("am", "am", "auto_right_margin")                 \
    X("bce", "ut", "back_color_erase")                 \
    X("km", "km", "has_meta_key")                      \
    X("mir", "mi", "move_insert_mode")                 \
    X("msgr", "ms", "move_standout_mode")              \
    X("npc", "NP", "no_pad_char")                      \
    X("xenl", "xn", "eat_newline_glitch")

#define AOS_NUMS(X)                                    \
    X("cols", "co", "columns")                         \
    X("it", "it", "init_tabs")                         \
    X("lines", "li", "lines")                          \
    X("colors", "Co", "max_colors")                    \
    X("pairs", "pa", "max_pairs")

#define AOS_STRS(X)                                                                 \
    X("bel", "bl", "bell", "\007")                                                  \
    X("blink", "mb", "enter_blink_mode", "\033[5m")                                 \
    X("bold", "md", "enter_bold_mode", "\033[1m")                                   \
    X("cbt", "bt", "back_tab", "\033[Z")                                            \
    X("civis", "vi", "cursor_invisible", "\033[?25l")                               \
    X("clear", "cl", "clear_screen", "\033[H\033[2J")                               \
    X("cnorm", "ve", "cursor_normal", "\033[?12l\033[?25h")                         \
    X("cr", "cr", "carriage_return", "\r")                                          \
    X("csr", "cs", "change_scroll_region", "\033[%i%p1%d;%p2%dr")                   \
    X("cub", "LE", "parm_left_cursor", "\033[%p1%dD")                               \
    X("cub1", "le", "cursor_left", "\b")                                            \
    X("cud", "DO", "parm_down_cursor", "\033[%p1%dB")                               \
    X("cud1", "do", "cursor_down", "\n")                                            \
    X("cuf", "RI", "parm_right_cursor", "\033[%p1%dC")                              \
    X("cuf1", "nd", "cursor_right", "\033[C")                                       \
    X("cup", "cm", "cursor_address", "\033[%i%p1%d;%p2%dH")                         \
    X("cuu", "UP", "parm_up_cursor", "\033[%p1%dA")                                 \
    X("cuu1", "up", "cursor_up", "\033[A")                                          \
    X("cvvis", "vs", "cursor_visible", "\033[?12;25h")                              \
    X("dch", "DC", "parm_dch", "\033[%p1%dP")                                       \
    X("dch1", "dc", "delete_character", "\033[P")                                   \
    X("dim", "mh", "enter_dim_mode", "\033[2m")                                     \
    X("dl", "DL", "parm_delete_line", "\033[%p1%dM")                                \
    X("dl1", "dl", "delete_line", "\033[M")                                         \
    X("ech", "ec", "erase_chars", "\033[%p1%dX")                                    \
    X("ed", "cd", "clr_eos", "\033[J")                                              \
    X("el", "ce", "clr_eol", "\033[K")                                              \
    X("el1", "cb", "clr_bol", "\033[1K")                                            \
    X("flash", "vb", "flash_screen", "\033[?5h$<100/>\033[?5l")                     \
    X("home", "ho", "cursor_home", "\033[H")                                        \
    X("hpa", "ch", "column_address", "\033[%i%p1%dG")                               \
    X("ht", "ta", "tab", "\t")                                                      \
    X("hts", "st", "set_tab", "\033H")                                              \
    X("ich", "IC", "parm_ich", "\033[%p1%d@")                                       \
    X("il", "AL", "parm_insert_line", "\033[%p1%dL")                                \
    X("il1", "al", "insert_line", "\033[L")                                         \
    X("ind", "sf", "scroll_forward", "\n")                                          \
    X("indn", "SF", "parm_index", "\033[%p1%dS")                                    \
    X("invis", "mk", "enter_secure_mode", "\033[8m")                                \
    X("kbs", "kb", "key_backspace", "\177")                                         \
    X("kcbt", "kB", "key_btab", "\033[Z")                                           \
    X("kcub1", "kl", "key_left", "\033OD")                                          \
    X("kcud1", "kd", "key_down", "\033OB")                                          \
    X("kcuf1", "kr", "key_right", "\033OC")                                         \
    X("kcuu1", "ku", "key_up", "\033OA")                                            \
    X("kdch1", "kD", "key_dc", "\033[3~")                                           \
    X("kend", "@7", "key_end", "\033OF")                                            \
    X("kf1", "k1", "key_f1", "\033OP")                                              \
    X("kf2", "k2", "key_f2", "\033OQ")                                              \
    X("kf3", "k3", "key_f3", "\033OR")                                              \
    X("kf4", "k4", "key_f4", "\033OS")                                              \
    X("kf5", "k5", "key_f5", "\033[15~")                                            \
    X("kf6", "k6", "key_f6", "\033[17~")                                            \
    X("kf7", "k7", "key_f7", "\033[18~")                                            \
    X("kf8", "k8", "key_f8", "\033[19~")                                            \
    X("kf9", "k9", "key_f9", "\033[20~")                                            \
    X("kf10", "k;", "key_f10", "\033[21~")                                          \
    X("kf11", "F1", "key_f11", "\033[23~")                                          \
    X("kf12", "F2", "key_f12", "\033[24~")                                          \
    X("khome", "kh", "key_home", "\033OH")                                          \
    X("kich1", "kI", "key_ic", "\033[2~")                                           \
    X("knp", "kN", "key_npage", "\033[6~")                                          \
    X("kpp", "kP", "key_ppage", "\033[5~")                                          \
    X("op", "op", "orig_pair", "\033[39;49m")                                       \
    X("rc", "rc", "restore_cursor", "\0338")                                        \
    X("rev", "mr", "enter_reverse_mode", "\033[7m")                                 \
    X("ri", "sr", "scroll_reverse", "\033M")                                        \
    X("rin", "SR", "parm_rindex", "\033[%p1%dT")                                    \
    X("ritm", "ZR", "exit_italics_mode", "\033[23m")                                \
    X("rmacs", "ae", "exit_alt_charset_mode", "\033(B")                             \
    X("rmam", "RA", "exit_am_mode", "\033[?7l")                                     \
    X("rmcup", "te", "exit_ca_mode", "\033[?1049l")                                 \
    X("rmir", "ei", "exit_insert_mode", "\033[4l")                                  \
    X("rmkx", "ke", "keypad_local", "\033[?1l\033>")                                \
    X("rmso", "se", "exit_standout_mode", "\033[27m")                               \
    X("rmul", "ue", "exit_underline_mode", "\033[24m")                              \
    X("sc", "sc", "save_cursor", "\0337")                                           \
    X("setab", "AB", "set_a_background", NULL)                                      \
    X("setaf", "AF", "set_a_foreground", NULL)                                      \
    X("sgr0", "me", "exit_attribute_mode", "\033(B\033[m")                          \
    X("sitm", "ZH", "enter_italics_mode", "\033[3m")                                \
    X("smacs", "as", "enter_alt_charset_mode", "\033(0")                            \
    X("smam", "SA", "enter_am_mode", "\033[?7h")                                    \
    X("smcup", "ti", "enter_ca_mode", "\033[?1049h")                                \
    X("smir", "im", "enter_insert_mode", "\033[4h")                                 \
    X("smkx", "ks", "keypad_xmit", "\033[?1h\033=")                                 \
    X("smso", "so", "enter_standout_mode", "\033[7m")                               \
    X("smul", "us", "enter_underline_mode", "\033[4m")                              \
    X("tbc", "ct", "clear_all_tabs", "\033[3g")                                     \
    X("u6", "u6", "user6", "\033[%i%d;%dR")                                         \
    X("u7", "u7", "user7", "\033[6n")                                               \
    X("u8", "u8", "user8", "\033[?%[;0123456789]c")                                 \
    X("u9", "u9", "user9", "\033[c")                                                \
    X("vpa", "cv", "row_address", "\033[%i%p1%dd")

#define NAME3(n, c, f) n,
#define CODE3(n, c, f) c,
#define FULL3(n, c, f) f,
#define NAME4(n, c, f, v) n,
#define CODE4(n, c, f, v) c,
#define FULL4(n, c, f, v) f,
#define VAL4(n, c, f, v) v,

NCURSES_CONST char *const boolnames[] = {AOS_BOOLS(NAME3) NULL};
NCURSES_CONST char *const boolcodes[] = {AOS_BOOLS(CODE3) NULL};
NCURSES_CONST char *const boolfnames[] = {AOS_BOOLS(FULL3) NULL};
NCURSES_CONST char *const numnames[] = {AOS_NUMS(NAME3) NULL};
NCURSES_CONST char *const numcodes[] = {AOS_NUMS(CODE3) NULL};
NCURSES_CONST char *const numfnames[] = {AOS_NUMS(FULL3) NULL};
NCURSES_CONST char *const strnames[] = {AOS_STRS(NAME4) NULL};
NCURSES_CONST char *const strcodes[] = {AOS_STRS(CODE4) NULL};
NCURSES_CONST char *const strfnames[] = {AOS_STRS(FULL4) NULL};
static const char *const strvalues[] = {AOS_STRS(VAL4) NULL};

struct aos_terminal {
    int set;
};
static TERMINAL the_terminal = {1};
TERMINAL *cur_term = NULL;

/* xterm-256color's colours, or the eight of plain xterm. */
static int many_colors(void) {
    const char *t = getenv("TERM");
    const char *ct = getenv("COLORTERM");
    if (ct && *ct)
        return 1;
    if (!t)
        return 0;
    return strstr(t, "256") || strstr(t, "kitty") || strstr(t, "ghostty") || strstr(t, "wezterm") ||
           strstr(t, "alacritty") || strstr(t, "direct") || strstr(t, "foot");
}

static const char *setaf(void) {
    return many_colors() ? "\033[%?%p1%{8}%<%t3%p1%d%e%p1%{16}%<%t9%p1%{8}%-%d%e38;5;%p1%d%;m" : "\033[3%p1%dm";
}

static const char *setab(void) {
    return many_colors() ? "\033[%?%p1%{8}%<%t4%p1%d%e%p1%{16}%<%t10%p1%{8}%-%d%e48;5;%p1%d%;m" : "\033[4%p1%dm";
}

static int known_term(const char *t) {
    return t && *t && strcmp(t, "dumb") != 0 && strcmp(t, "unknown") != 0;
}

static int index_of(NCURSES_CONST char *const *names, const char *name) {
    if (!name)
        return -1;
    for (int i = 0; names[i]; i++)
        if (strcmp(names[i], name) == 0)
            return i;
    return -1;
}

/* COLUMNS/LINES, else the terminal's size, else 80x24: what ncurses reports for co/li. */
static int size(int cols) {
    const char *env = getenv(cols ? "COLUMNS" : "LINES");
    if (env && atoi(env) > 0)
        return atoi(env);
    struct winsz ws;
    for (int fd = 1; fd >= 0; fd--) {
        if (__aos_winsize(fd, &ws) == 0) {
            int v = cols ? ws.col : ws.row;
            if (v > 0)
                return v;
        }
    }
    return cols ? 80 : 24;
}

static int num_value(int i) {
    const char *name = numnames[i];
    if (strcmp(name, "cols") == 0)
        return size(1);
    if (strcmp(name, "lines") == 0)
        return size(0);
    if (strcmp(name, "it") == 0)
        return 8;
    if (strcmp(name, "colors") == 0)
        return many_colors() ? 256 : 8;
    return many_colors() ? 65536 : 64; /* pairs */
}

static char *str_value(int i) {
    const char *v = strvalues[i];
    if (!v)
        v = strcmp(strnames[i], "setaf") == 0 ? setaf() : setab();
    return (char *)v;
}

/* ---- terminfo ---------------------------------------------------------------------------- */

int setupterm(const char *term, int fd, int *errret) {
    (void)fd;
    if (!term)
        term = getenv("TERM");
    if (!known_term(term)) {
        if (errret)
            *errret = 0;
        return -1;
    }
    cur_term = &the_terminal;
    if (errret)
        *errret = 1;
    return 0;
}

int del_curterm(TERMINAL *t) {
    (void)t;
    return 0;
}

/* -1: not a boolean capability. */
int tigetflag(const char *name) {
    return index_of(boolnames, name) >= 0 ? 1 : (index_of(numnames, name) >= 0 || index_of(strnames, name) >= 0 ? -1 : 0);
}

/* -1: absent; -2: not a numeric capability. */
int tigetnum(const char *name) {
    int i = index_of(numnames, name);
    if (i >= 0)
        return num_value(i);
    return index_of(boolnames, name) >= 0 || index_of(strnames, name) >= 0 ? -2 : -1;
}

/* NULL: absent; (char *)-1: not a string capability. */
char *tigetstr(const char *name) {
    int i = index_of(strnames, name);
    if (i >= 0)
        return str_value(i);
    return index_of(boolnames, name) >= 0 || index_of(numnames, name) >= 0 ? (char *)-1 : NULL;
}

/* ---- termcap ----------------------------------------------------------------------------- */

int tgetent(char *bp, const char *name) {
    (void)bp;
    if (!known_term(name))
        return 0;
    cur_term = &the_terminal;
    return 1;
}

int tgetflag(const char *code) {
    return index_of(boolcodes, code) >= 0;
}

int tgetnum(const char *code) {
    int i = index_of(numcodes, code);
    return i >= 0 ? num_value(i) : -1;
}

char *tgetstr(const char *code, char **area) {
    int i = index_of(strcodes, code);
    if (i < 0)
        return NULL;
    char *v = str_value(i);
    if (area && *area) {
        char *out = *area;
        strcpy(out, v);
        *area += strlen(v) + 1;
        return out;
    }
    return v;
}

char *tgoto(const char *cap, int col, int row) {
    return tparm(cap, row, col, 0, 0, 0, 0, 0, 0, 0);
}

/* ---- parameters and output --------------------------------------------------------------- */

/* From `p` (just after a %t or %e), the % of the matching %e (when `stop_at_else`) or %;. */
static const char *skip_branch(const char *p, int stop_at_else) {
    int level = 0;
    for (; *p; p++) {
        if (*p != '%' || !p[1])
            continue;
        p++;
        if (*p == '?')
            level++;
        else if (*p == ';') {
            if (level == 0)
                return p;
            level--;
        } else if (*p == 'e' && level == 0 && stop_at_else)
            return p;
    }
    return p - 1;
}

/* The terminfo parameter language (terminfo(5), "Parameterized Strings"). %s formats its
 * parameter as a number: prim_tty passes numbers only, and a number taken for a pointer would
 * read arbitrary memory. */
char *tparm(const char *str, long p1, long p2, long p3, long p4, long p5, long p6, long p7, long p8, long p9) {
    static char out[1024];
    static long svars[26];
    long dvars[26] = {0};
    long params[9] = {p1, p2, p3, p4, p5, p6, p7, p8, p9};
    long stack[32];
    int sp = 0, next = 0;
    size_t o = 0;
    if (!str)
        return NULL;

#define PUT(c) do { if (o < sizeof(out) - 1) out[o++] = (char)(c); } while (0)
#define PUSH(v) do { long v_ = (v); if (sp < 32) stack[sp++] = v_; } while (0)
#define POP() (sp > 0 ? stack[--sp] : (next < 9 ? params[next++] : 0))

    for (const char *p = str; *p; p++) {
        if (*p != '%') {
            PUT(*p);
            continue;
        }
        if (!*++p)
            break;
        long a, b;
        switch (*p) {
        case '%': PUT('%'); break;
        case 'p':
            if (p[1] >= '1' && p[1] <= '9')
                PUSH(params[*++p - '1']);
            break;
        case 'P':
            if (p[1] >= 'a' && p[1] <= 'z')
                dvars[*++p - 'a'] = POP();
            else if (p[1] >= 'A' && p[1] <= 'Z')
                svars[*++p - 'A'] = POP();
            break;
        case 'g':
            if (p[1] >= 'a' && p[1] <= 'z')
                PUSH(dvars[*++p - 'a']);
            else if (p[1] >= 'A' && p[1] <= 'Z')
                PUSH(svars[*++p - 'A']);
            break;
        case '\'':
            if (p[1]) {
                PUSH((unsigned char)*++p);
                if (p[1] == '\'')
                    p++;
            }
            break;
        case '{':
            a = 0;
            while (p[1] >= '0' && p[1] <= '9')
                a = a * 10 + (*++p - '0');
            if (p[1] == '}')
                p++;
            PUSH(a);
            break;
        case 'l': (void)POP(); PUSH(0); break;
        case '+': b = POP(); a = POP(); PUSH(a + b); break;
        case '-': b = POP(); a = POP(); PUSH(a - b); break;
        case '*': b = POP(); a = POP(); PUSH(a * b); break;
        case '/': b = POP(); a = POP(); PUSH(b ? a / b : 0); break;
        case 'm': b = POP(); a = POP(); PUSH(b ? a % b : 0); break;
        case '&': b = POP(); a = POP(); PUSH(a & b); break;
        case '|': b = POP(); a = POP(); PUSH(a | b); break;
        case '^': b = POP(); a = POP(); PUSH(a ^ b); break;
        case '=': b = POP(); a = POP(); PUSH(a == b); break;
        case '<': b = POP(); a = POP(); PUSH(a < b); break;
        case '>': b = POP(); a = POP(); PUSH(a > b); break;
        case 'A': b = POP(); a = POP(); PUSH(a && b); break;
        case 'O': b = POP(); a = POP(); PUSH(a || b); break;
        case '!': PUSH(!POP()); break;
        case '~': PUSH(~POP()); break;
        case 'i': params[0]++; params[1]++; break;
        case 'c': a = POP(); PUT(a ? a : 0200); break;
        case '?': break;
        case ';': break;
        case 't':
            if (!POP())
                p = skip_branch(p + 1, 1);
            break;
        case 'e': p = skip_branch(p + 1, 0); break;
        default: {
            /* %[[:]flags][width[.precision]][doxXs] */
            char fmt[32] = "%";
            size_t f = 1;
            if (*p == ':')
                p++;
            while (*p && strchr("-+# 0123456789.", *p) && f < sizeof(fmt) - 3)
                fmt[f++] = *p++;
            if (!*p || !strchr("doxXs", *p)) {
                if (!*p)
                    p--;
                break;
            }
            fmt[f++] = 'l';
            fmt[f++] = *p == 's' ? 'd' : *p;
            fmt[f] = 0;
            char num[64];
            int n = snprintf(num, sizeof(num), fmt, POP());
            for (int i = 0; i < n && i < (int)sizeof(num) - 1; i++)
                PUT(num[i]);
        }
        }
    }
    out[o] = 0;
    return out;
#undef PUT
#undef PUSH
#undef POP
}

/* Output `str` through `putc`, without its $<...> padding: terminals today need none. */
int tputs(const char *str, int affcnt, int (*putc)(int)) {
    (void)affcnt;
    if (!str || str == (const char *)-1)
        return -1;
    for (const char *p = str; *p; p++) {
        if (p[0] == '$' && p[1] == '<') {
            const char *end = strchr(p, '>');
            if (end) {
                p = end;
                continue;
            }
        }
        putc((unsigned char)*p);
    }
    return 0;
}
