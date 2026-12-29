/*
 * Restarts the phone into its bootloader: busybox's reboot can't pass a
 * reason. No libc, so it needs nothing on the phone. build.sh tools builds it.
 */
#include <linux/reboot.h>
#include <asm/unistd.h>

void _start(void)
{
	register long x8 asm("x8") = __NR_reboot;
	register long x0 asm("x0") = LINUX_REBOOT_MAGIC1;
	register long x1 asm("x1") = LINUX_REBOOT_MAGIC2;
	register long x2 asm("x2") = LINUX_REBOOT_CMD_RESTART2;
	register const char *x3 asm("x3") = "bootloader";

	asm volatile("svc 0" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2), "r"(x3) : "memory");
	x8 = __NR_exit;
	x0 = 1;
	asm volatile("svc 0" : : "r"(x8), "r"(x0));
	__builtin_unreachable();
}
