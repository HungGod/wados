/*
 * The charging zones' arithmetic, off the phone, with the zones read from the
 * trial's device tree: mobile/scripts/build.sh test
 */
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include "bq25890_guard.h"

static int bad;
#define CHECK(c, ...) do { if (!(c) && ++bad <= 10) { printf("FAIL %s: ", #c); printf(__VA_ARGS__); puts(""); } } while (0)

/* Stock Android's own limits on this phone, as <up to C, mV, mA>. */
static const int stock[][3] = { {0, 4200, 1000}, {10, 4250, 3000}, {15, 4500, 3000}, {45, 4500, 4000}, {60, 4200, 4000} };

int main(int argc, char **argv)
{
	struct bq25890_zone z[BQ25890_GUARD_MAX_ZONES];
	int n = (argc - 1) / 3;

	if (argc < 7 || (argc - 1) % 3 || n > BQ25890_GUARD_MAX_ZONES)
		return 2;
	for (int i = 0; i < n; i++)
		z[i] = (struct bq25890_zone){ atoi(argv[1 + i * 3]) * 10, atoi(argv[2 + i * 3]), atoi(argv[3 + i * 3]) };
	CHECK(bq25890_guard_valid(z, n), "the device tree's zones");

	/* From every state to every temperature the gauge can report. */
	for (int prev = BQ25890_GUARD_NONE; prev < n; prev++)
		for (int t = -400; t <= 875; t++) {
			int now = bq25890_guard_find(z, n, t), next = bq25890_guard_next(z, n, prev, t);
			unsigned ua = bq25890_guard_ua(z, next);

			CHECK(next >= BQ25890_GUARD_COLD && next < n, "zone %d", next);
			/* Never more current or voltage than the temperature allows. */
			CHECK(ua <= bq25890_guard_ua(z, now), "prev %d t %d", prev, t);
			if (ua)
				CHECK(z[next].uv <= z[now].uv, "prev %d t %d", prev, t);
			if (t < 0 || t >= 500)
				CHECK(!ua, "charging at %d", t);
			for (int s = 0; ua && s < 5; s++)
				if (t < stock[s][0] * 10) {
					CHECK(z[next].uv <= stock[s][1] * 1000u && ua <= stock[s][2] * 1000u, "above stock at %d", t);
					break;
				}
		}

	/* No flapping: a tenth of a degree back and forth settles. */
	for (int i = 0; i < n; i++) {
		int zone = bq25890_guard_find(z, n, z[i].from), changes = 0;

		for (int k = 0; k < 100; k++) {
			int next = bq25890_guard_next(z, n, zone, z[i].from - (k & 1));

			changes += next != zone;
			zone = next;
		}
		CHECK(changes <= 1, "%d changes at %d", changes, z[i].from);
	}
	/* Recovers once it's really warm, or really cooler. */
	CHECK(bq25890_guard_next(z, n, BQ25890_GUARD_COLD, 250) == bq25890_guard_find(z, n, 250), "cold to warm");
	CHECK(bq25890_guard_next(z, n, n - 1, 300) == bq25890_guard_find(z, n, 300), "hot to warm");
	/* An open (-40 C) or shorted (87.5 C) thermistor isn't a battery. */
	CHECK(!bq25890_guard_plausible(-400) && !bq25890_guard_plausible(875) && bq25890_guard_plausible(250), "plausible");
	/* Zones that never stop, or go backwards, are refused. */
	struct bq25890_zone w[2] = { { 0, 4200000, 1000000 }, { 450, 4200000, 1000000 } };
	CHECK(!bq25890_guard_valid(w, 2), "no stop");
	w[1] = (struct bq25890_zone){ -10, 0, 0 };
	CHECK(!bq25890_guard_valid(w, 2), "backwards");
	printf(bad ? "%d failures\n" : "ok   charging zones, every temperature from every state\n", bad);
	return !!bad;
}
