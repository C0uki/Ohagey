// The one thing Rust cannot say: __try and __except (decision 0017).
//
// No headers, so that anything able to compile C for Windows will do.

#define EXECUTE_HANDLER 1
#define CONTINUE_SEARCH 0

// Swallowing these costs more than it saves. The first two are a debugger
// talking. After a stack overflow the guard page is gone, and nothing can be
// promised about code that goes on running on that stack.
static int filter(unsigned long code)
{
    switch (code)
    {
    case 0x80000003: // EXCEPTION_BREAKPOINT
    case 0x80000004: // EXCEPTION_SINGLE_STEP
    case 0xC00000FD: // EXCEPTION_STACK_OVERFLOW
        return CONTINUE_SEARCH;
    default:
        return EXECUTE_HANDLER;
    }
}

int ohagey_guard_filter(unsigned long code)
{
    return filter(code);
}

// Calls `body`. Returns 0, or the code of the fault that ended it.
unsigned long ohagey_guard(void (*body)(void *), void *context)
{
    unsigned long code = 0;
    __try
    {
        body(context);
    }
    __except (code = _exception_code(), filter(code))
    {
        return code;
    }
    return 0;
}
