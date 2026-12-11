#include <stdexcept>

static int divide(int a, int b)
{
    if (b == 0)
        throw std::domain_error("division by zero");
    return a / b;
}

extern "C" int risky_divide(int a, int b, int *out)
{
    try {
        *out = divide(a, b);
        return 0;
    } catch (const std::exception &) {
        return -1;
    }
}
