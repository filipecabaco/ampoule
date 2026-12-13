/* A built-in terminal description standing in for ncurses' termcap and terminfo, for prim_tty
 * (engine/patches/prim-tty-wasi.patch): xterm's capabilities, which the terminals people use today
 * (Terminal.app, iTerm2, Ghostty, WezTerm, kitty, Alacritty, GNOME Terminal, tmux, screen, ...)
 * all understand. Any TERM but an unset or empty one, "dumb" and "unknown" gets it.
 *
 * Both of ncurses' interfaces, as the OTP releases use them: termcap (tgetent, tgetnum, tgetflag,
 * tgetstr, tgoto; two-letter codes) and terminfo (setupterm, tigetstr, tparm and the name tables
 * behind io_ansi:tinfo/0). Implemented in src/term.c. */
#ifndef AMPOULE_OS_TERM_H
#define AMPOULE_OS_TERM_H

#ifndef NCURSES_CONST
#define NCURSES_CONST const
#endif


typedef struct aos_terminal TERMINAL;
extern TERMINAL *cur_term;

int setupterm(const char *term, int fd, int *errret);
int del_curterm(TERMINAL *t);
int tigetflag(const char *name);
int tigetnum(const char *name);
char *tigetstr(const char *name);
/* ncurses' tparm takes nine parameters after the string; prim_tty passes them all. */
char *tparm(const char *str, long p1, long p2, long p3, long p4, long p5, long p6, long p7, long p8, long p9);
int tputs(const char *str, int affcnt, int (*putc)(int));

int tgetent(char *bp, const char *name);
int tgetflag(const char *code);
int tgetnum(const char *code);
char *tgetstr(const char *code, char **area);
char *tgoto(const char *cap, int col, int row);

extern NCURSES_CONST char *const boolnames[], *const boolcodes[], *const boolfnames[];
extern NCURSES_CONST char *const numnames[], *const numcodes[], *const numfnames[];
extern NCURSES_CONST char *const strnames[], *const strcodes[], *const strfnames[];

#endif
