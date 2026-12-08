/*
 * saya_example.h: saya's example as its iOS app's Swift shell sees it (graphics library plan,
 * checkpoint 3). The template a project's own header starts from.
 *
 * A plain C interface over the example's app (core/saya-example/src/ios.rs, which a test holds to
 * this file). Most of the calls are saya-run's C runner's, the ones every app has; the start and
 * saya_example_eye are the example's own. Swift imports it as the module `SayaExampleC`
 * (module.modulemap beside it) and links libsaya_example.a, which ios/Config/build-rust.sh
 * builds.
 *
 * Every call is made on the main thread. Sizes and positions are in points, times in seconds on
 * one monotonic clock (CACurrentMediaTime, a UITouch's timestamp).
 */
#ifndef SAYA_EXAMPLE_H
#define SAYA_EXAMPLE_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* The running example: its GPU, what it draws and the view it draws to. */
typedef struct SayaExample SayaExample;

/* What saya_example_touch is told. */
enum {
    SAYA_TOUCH_BEGAN = 0,
    SAYA_TOUCH_MOVED = 1,
    SAYA_TOUCH_ENDED = 2,
    SAYA_TOUCH_CANCELLED = 3,
};

/* What saya_example_key's modifiers hold, OR-ed together. */
enum {
    SAYA_KEY_SHIFT = 1,
    SAYA_KEY_COMMAND = 2, /* Command or Control */
    SAYA_KEY_ALT = 4,
    SAYA_KEY_REPEAT = 8, /* the key is repeating while held */
};

/* How hot the device is (saya_example_heat): ProcessInfo.ThermalState's own numbers. */
enum {
    SAYA_HEAT_NOMINAL = 0,
    SAYA_HEAT_FAIR = 1,
    SAYA_HEAT_SERIOUS = 2,
    SAYA_HEAT_CRITICAL = 3,
};

/*
 * Starts the example drawing to `layer`, a CAMetalLayer (the app's view's layer), whose view is
 * `width` x `height` points at `scale` pixels a point; post-processed unless `post` is false.
 * Every pipeline is built before it returns. NULL for `layer` starts one that draws only into
 * captures, for tests. Returns NULL on failure, and saya_example_last_error says why.
 */
SayaExample *saya_example_start(void *layer, float width, float height, float scale, bool post);

/*
 * Why the last call that failed on this thread failed, or NULL if none has. Valid until the next
 * failing call on this thread.
 */
const char *saya_example_last_error(void);

/*
 * Advances to `seconds` and draws a frame: once per display refresh. Returns 1 when this frame was
 * the first on screen (lift the launch cover), 0 otherwise, and -1 if drawing failed
 * (saya_example_last_error says why). A lost GPU device starts the example again first.
 */
int32_t saya_example_frame(SayaExample *app, double seconds);

/* The view changed size or scale (a rotation, a new screen). */
void saya_example_resize(SayaExample *app, float width, float height, float scale);

/*
 * A touch, by an id the app keeps for it from began to ended or cancelled, at (`x`, `y`) points in
 * the view: one finger orbits, two pinch.
 */
void saya_example_touch(SayaExample *app, int32_t phase, int32_t id, float x, float y,
                        double seconds);

/*
 * A key on an attached keyboard went down (`down`) or up: `code` is its USB HID usage (UIKey's
 * keyCode), `key` the character it types (13 for Return, 8 or 127 for Backspace, 27 for Escape;
 * 0 for none, as for an arrow or Shift), `modifiers` the SAYA_KEY_ bits. Returns whether it did
 * anything.
 */
bool saya_example_key(SayaExample *app, uint32_t code, uint32_t key, bool down, uint32_t modifiers);

/*
 * The app is stepping back (false: going to the background, a call coming in) or has returned.
 */
void saya_example_active(SayaExample *app, bool active);

/*
 * The device's heat changed (one of the SAYA_HEAT_ codes). False for a code that isn't one.
 */
bool saya_example_heat(SayaExample *app, int32_t heat);

/* Where the camera is, into `out`: x, y and z. False for a NULL app or `out`. */
bool saya_example_eye(SayaExample *app, float *out);

/* Frees text the library gave. NULL does nothing. (The example gives none yet; a project's own
   calls that return text use it.) */
void saya_example_free_text(char *text);

/* Ends the example and frees it. NULL does nothing. */
void saya_example_stop(SayaExample *app);

#ifdef __cplusplus
}
#endif

#endif /* SAYA_EXAMPLE_H */
