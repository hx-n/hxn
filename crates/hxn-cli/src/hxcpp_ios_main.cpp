// Starts the program that hxcpp built as a static library for iOS.
//
// UIKit owns the main thread. When the program links a window host, the host's
// loop, xwindow_run_turns, takes the main thread, and the program runs as a fiber
// on it: each turn of the loop resumes the fiber, and a wait with nothing to
// return suspends it until the next turn. Without a window host the program runs
// on the main thread directly.
#include <stdio.h>
#include <stdlib.h>
#include <sys/mman.h>

extern "C" const char *hxRunLibrary();
extern "C" void hxcpp_set_top_of_stack();
extern "C" int xwindow_run_turns(int (*turn)(void *), void *data) __attribute__((weak_import));
extern "C" void xwindow_set_turn_yield(void (*suspend)(void)) __attribute__((weak_import));

// Saves the callee-saved registers on the current stack, stores its stack pointer
// in *from, and resumes the stack whose pointer is to.
extern "C" void hxn_switch(void **from, void *to);
// The first frame of the fiber: calls the function in a callee-saved register.
extern "C" void hxn_fiber_start();

#if defined(__aarch64__)
asm(".text\n"
    ".p2align 2\n"
    ".globl _hxn_switch\n"
    "_hxn_switch:\n"
    "  sub sp, sp, #160\n"
    "  stp x19, x20, [sp, #0]\n"
    "  stp x21, x22, [sp, #16]\n"
    "  stp x23, x24, [sp, #32]\n"
    "  stp x25, x26, [sp, #48]\n"
    "  stp x27, x28, [sp, #64]\n"
    "  stp x29, x30, [sp, #80]\n"
    "  stp d8, d9, [sp, #96]\n"
    "  stp d10, d11, [sp, #112]\n"
    "  stp d12, d13, [sp, #128]\n"
    "  stp d14, d15, [sp, #144]\n"
    "  mov x2, sp\n"
    "  str x2, [x0]\n"
    "  mov sp, x1\n"
    "  ldp x19, x20, [sp, #0]\n"
    "  ldp x21, x22, [sp, #16]\n"
    "  ldp x23, x24, [sp, #32]\n"
    "  ldp x25, x26, [sp, #48]\n"
    "  ldp x27, x28, [sp, #64]\n"
    "  ldp x29, x30, [sp, #80]\n"
    "  ldp d8, d9, [sp, #96]\n"
    "  ldp d10, d11, [sp, #112]\n"
    "  ldp d12, d13, [sp, #128]\n"
    "  ldp d14, d15, [sp, #144]\n"
    "  add sp, sp, #160\n"
    "  ret\n"
    ".globl _hxn_fiber_start\n"
    "_hxn_fiber_start:\n"
    "  blr x19\n"
    "  brk #0\n");
enum { SAVED = 160, PC_SLOT = 11, FN_SLOT = 0 };
#elif defined(__x86_64__)
asm(".text\n"
    ".globl _hxn_switch\n"
    "_hxn_switch:\n"
    "  pushq %rbp\n"
    "  pushq %rbx\n"
    "  pushq %r12\n"
    "  pushq %r13\n"
    "  pushq %r14\n"
    "  pushq %r15\n"
    "  movq %rsp, (%rdi)\n"
    "  movq %rsi, %rsp\n"
    "  popq %r15\n"
    "  popq %r14\n"
    "  popq %r13\n"
    "  popq %r12\n"
    "  popq %rbx\n"
    "  popq %rbp\n"
    "  ret\n"
    ".globl _hxn_fiber_start\n"
    "_hxn_fiber_start:\n"
    "  callq *%r12\n"
    "  ud2\n");
// Six registers, then the return address; 16 bytes stay above it so that the
// stack is aligned at the call in hxn_fiber_start.
enum { SAVED = 72, PC_SLOT = 6, FN_SLOT = 3 };
#else
#error "hxn's iOS entry supports arm64 and x86_64"
#endif

static const size_t STACK_SIZE = 16 << 20;
static void *loop_sp;
static void *fiber_sp;
static bool finished;
static int status;

static void suspend() { hxn_switch(&fiber_sp, loop_sp); }

static int run() {
	hxcpp_set_top_of_stack();
	const char *error = hxRunLibrary();
	if (error) {
		fprintf(stderr, "%s\n", error);
		return 1;
	}
	return 0;
}

static void fiber() {
	status = run();
	finished = true;
	suspend();
}

static int turn(void *) {
	hxn_switch(&loop_sp, fiber_sp);
	if (finished) {
		// The loop never ends on iOS, so the program's end ends the process.
		fflush(stdout);
		exit(status);
	}
	return 1;
}

int main() {
	if (!xwindow_run_turns)
		return run();
	char *stack = (char *)mmap(nullptr, STACK_SIZE, PROT_READ | PROT_WRITE,
		MAP_PRIVATE | MAP_ANON, -1, 0);
	if (stack == MAP_FAILED) {
		perror("hxn: the program's stack");
		return 1;
	}
	// The lowest page catches an overflow.
	mprotect(stack, 4096, PROT_NONE);
	void **frame = (void **)(stack + STACK_SIZE - SAVED);
	for (int i = 0; i < SAVED / (int)sizeof(void *); i++)
		frame[i] = nullptr;
	frame[PC_SLOT] = (void *)&hxn_fiber_start;
	frame[FN_SLOT] = (void *)&fiber;
	fiber_sp = frame;
	xwindow_set_turn_yield(suspend);
	if (xwindow_run_turns(turn, nullptr) < 0)
		return 1;
	return status;
}
