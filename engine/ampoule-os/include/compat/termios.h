/* Terminal modes, through the runtime: tcgetattr/tcsetattr reach the host terminal behind the
 * app's own stdin, stdout or stderr (runner/src/tty.rs) and fail with ENOTTY on anything else.
 * Linux's layout and numbering; the runtime maps the flags below to the host's and leaves every
 * other host setting (speeds, the control modes but character size and parity) as it is. */
#ifndef AMPOULE_OS_TERMIOS_H
#define AMPOULE_OS_TERMIOS_H

#include <errno.h>
#include <stdint.h>

typedef unsigned char cc_t;
typedef unsigned int speed_t;
typedef unsigned int tcflag_t;

#define NCCS 32

struct termios {
    tcflag_t c_iflag;
    tcflag_t c_oflag;
    tcflag_t c_cflag;
    tcflag_t c_lflag;
    cc_t c_line;
    cc_t c_cc[NCCS];
    speed_t __c_ispeed;
    speed_t __c_ospeed;
};

#define VINTR 0
#define VQUIT 1
#define VERASE 2
#define VKILL 3
#define VEOF 4
#define VTIME 5
#define VMIN 6
#define VSTART 8
#define VSTOP 9
#define VSUSP 10
#define VEOL 11
#define VREPRINT 12
#define VDISCARD 13
#define VWERASE 14
#define VLNEXT 15
#define VEOL2 16

#define IGNBRK 0000001
#define BRKINT 0000002
#define IGNPAR 0000004
#define PARMRK 0000010
#define INPCK 0000020
#define ISTRIP 0000040
#define INLCR 0000100
#define IGNCR 0000200
#define ICRNL 0000400
#define IXON 0002000
#define IXANY 0004000
#define IXOFF 0010000
#define IMAXBEL 0020000
#define IUTF8 0040000

#define OPOST 0000001
#define ONLCR 0000004
#define OCRNL 0000010
#define ONOCR 0000020
#define ONLRET 0000040

#define CSIZE 0000060
#define CS5 0000000
#define CS6 0000020
#define CS7 0000040
#define CS8 0000060
#define CSTOPB 0000100
#define CREAD 0000200
#define PARENB 0000400
#define PARODD 0001000
#define HUPCL 0002000
#define CLOCAL 0004000

#define ISIG 0000001
#define ICANON 0000002
#define ECHO 0000010
#define ECHOE 0000020
#define ECHOK 0000040
#define ECHONL 0000100
#define NOFLSH 0000200
#define TOSTOP 0000400
#define ECHOCTL 0001000
#define ECHOPRT 0002000
#define ECHOKE 0004000
#define IEXTEN 0100000

#define B0 0000000
#define B38400 0000017

#define TCSANOW 0
#define TCSADRAIN 1
#define TCSAFLUSH 2

#ifdef AOS_IMPORT
AOS_IMPORT(tcgetattr) int32_t __aos_tcgetattr(int32_t fd, struct termios *t);
AOS_IMPORT(tcsetattr) int32_t __aos_tcsetattr(int32_t fd, int32_t action, const struct termios *t);
static inline int tcgetattr(int fd, struct termios *t) { return __aos_ret(__aos_tcgetattr(fd, t)); }
static inline int tcsetattr(int fd, int a, const struct termios *t) { return __aos_ret(__aos_tcsetattr(fd, a, t)); }
#else
static inline int tcgetattr(int fd, struct termios *t) { (void)fd; (void)t; errno = ENOTTY; return -1; }
static inline int tcsetattr(int fd, int a, const struct termios *t) { (void)fd; (void)a; (void)t; errno = ENOTTY; return -1; }
#endif

static inline void cfmakeraw(struct termios *t) {
    t->c_iflag &= ~(IGNBRK | BRKINT | PARMRK | ISTRIP | INLCR | IGNCR | ICRNL | IXON);
    t->c_oflag &= ~OPOST;
    t->c_lflag &= ~(ECHO | ECHONL | ICANON | ISIG | IEXTEN);
    t->c_cflag &= ~(CSIZE | PARENB);
    t->c_cflag |= CS8;
    t->c_cc[VMIN] = 1;
    t->c_cc[VTIME] = 0;
}
static inline speed_t cfgetospeed(const struct termios *t) { return t->__c_ospeed; }
static inline speed_t cfgetispeed(const struct termios *t) { return t->__c_ispeed; }

#endif
