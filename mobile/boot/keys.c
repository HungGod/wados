/* Prints "up" and "down" for the volume keys held now. No C library. */
#include <linux/input-event-codes.h>
#include <linux/ioctl.h>
#include <asm/unistd.h>
#include <linux/fcntl.h>

/* As linux/input.h, which wants a C library. */
#define EVIOCGKEY(len) _IOC(_IOC_READ, 'E', 0x18, len)

static long sys(long n, long a, long b, long c, long d)
{
	register long x8 asm("x8") = n;
	register long x0 asm("x0") = a;
	register long x1 asm("x1") = b;
	register long x2 asm("x2") = c;
	register long x3 asm("x3") = d;

	asm volatile("svc 0" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2), "r"(x3) : "memory");
	return x0;
}

void _start(void)
{
	static char path[] = "/dev/input/event0";
	unsigned char held[KEY_CNT / 8 + 1];
	int i, up = 0, down = 0;

	for (i = 0; i < 10; i++) {
		long fd;
		unsigned int b;

		path[sizeof(path) - 2] = '0' + i;
		fd = sys(__NR_openat, AT_FDCWD, (long)path, O_RDONLY, 0);
		if (fd < 0)
			continue;
		for (b = 0; b < sizeof(held); b++)
			((volatile unsigned char *)held)[b] = 0;
		if (sys(__NR_ioctl, fd, EVIOCGKEY(sizeof(held)), (long)held, 0) >= 0) {
			up |= held[KEY_VOLUMEUP / 8] >> (KEY_VOLUMEUP % 8) & 1;
			down |= held[KEY_VOLUMEDOWN / 8] >> (KEY_VOLUMEDOWN % 8) & 1;
		}
		sys(__NR_close, fd, 0, 0, 0);
	}
	if (up)
		sys(__NR_write, 1, (long)"up\n", 3, 0);
	if (down)
		sys(__NR_write, 1, (long)"down\n", 5, 0);
	sys(__NR_exit, 0, 0, 0, 0);
	__builtin_unreachable();
}
