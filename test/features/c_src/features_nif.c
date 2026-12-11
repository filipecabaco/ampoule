/* What NIFs can use: longjmp, a thread, and (risky.cc) C++ exceptions. */
#include <setjmp.h>

#include "erl_nif.h"

int risky_divide(int a, int b, int *out); /* risky.cc: 0, or -1 when it caught an exception */

static jmp_buf jump;

static void unwind(int n)
{
    longjmp(jump, n);
}

static ERL_NIF_TERM longjmp_nif(ErlNifEnv *env, int argc, const ERL_NIF_TERM argv[])
{
    int n;
    if (argc != 1 || !enif_get_int(env, argv[0], &n))
        return enif_make_badarg(env);
    int got = setjmp(jump);
    if (got == 0)
        unwind(n);
    return enif_make_int(env, got);
}

static void *doubled(void *arg)
{
    *(int *)arg *= 2;
    return NULL;
}

static ERL_NIF_TERM thread_nif(ErlNifEnv *env, int argc, const ERL_NIF_TERM argv[])
{
    int n;
    ErlNifTid tid;
    char name[] = "features";
    if (argc != 1 || !enif_get_int(env, argv[0], &n))
        return enif_make_badarg(env);
    if (enif_thread_create(name, &tid, doubled, &n, NULL) != 0)
        return enif_make_atom(env, "no_thread");
    enif_thread_join(tid, NULL);
    return enif_make_int(env, n);
}

static ERL_NIF_TERM divide_nif(ErlNifEnv *env, int argc, const ERL_NIF_TERM argv[])
{
    int a, b, out;
    if (argc != 2 || !enif_get_int(env, argv[0], &a) || !enif_get_int(env, argv[1], &b))
        return enif_make_badarg(env);
    if (risky_divide(a, b, &out) != 0)
        return enif_make_atom(env, "caught");
    return enif_make_int(env, out);
}

static ErlNifFunc funcs[] = {
    {"longjmp", 1, longjmp_nif, 0},
    {"thread", 1, thread_nif, 0},
    {"divide", 2, divide_nif, 0},
};

ERL_NIF_INIT(Elixir.Features.Nif, funcs, NULL, NULL, NULL, NULL)
