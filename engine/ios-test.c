// What an iOS app does to run ERTS, as a program for the simulator (scripts/ios.exs test).
#include <errno.h>
#include <unistd.h>

extern void erl_start(int argc, char **argv);

// A device forbids starting a process, which the simulator would allow.
pid_t fork(void) {
    errno = EPERM;
    return -1;
}

int main(int argc, char **argv) {
    erl_start(argc, argv);
    return 0;
}
