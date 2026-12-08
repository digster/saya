/*
 * saya_walk.h: saya's walk as its iOS app's Swift shell sees it (the additions plan, checkpoint
 * 3), made from the example's header as `saya new` makes a project's, with the two calls the
 * example leaves out: the safe area and the pads.
 *
 * A plain C interface over the walk's app (saya-walk/src/ios.rs, which a test holds to this file).
 * Most of the calls are saya-run's C runner's, the ones every app has; the start and
 * saya_walk_walker are the walk's own. Swift imports it as the module `SayaWalkC`
 * (module.modulemap beside it) and links libsaya_walk.a, which ios/Config/build-rust.sh builds.
 *
 * Every call is made on the main thread. Sizes and positions are in points, times in seconds on
 * one monotonic clock (CACurrentMediaTime, a UITouch's timestamp).
 */
#ifndef SAYA_WALK_H
#define SAYA_WALK_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* The running walk: its GPU, what it draws and the view it draws to. */
typedef struct SayaWalk SayaWalk;

/* What saya_walk_touch is told. */
enum {
    SAYA_TOUCH_BEGAN = 0,
    SAYA_TOUCH_MOVED = 1,
    SAYA_TOUCH_ENDED = 2,
    SAYA_TOUCH_CANCELLED = 3,
};

/* What saya_walk_key's modifiers hold, OR-ed together. */
enum {
    SAYA_KEY_SHIFT = 1,
    SAYA_KEY_COMMAND = 2, /* Command or Control */
    SAYA_KEY_ALT = 4,
    SAYA_KEY_REPEAT = 8, /* the key is repeating while held */
};

/* How hot the device is (saya_walk_heat): ProcessInfo.ThermalState's own numbers. */
enum {
    SAYA_HEAT_NOMINAL = 0,
    SAYA_HEAT_FAIR = 1,
    SAYA_HEAT_SERIOUS = 2,
    SAYA_HEAT_CRITICAL = 3,
};

/*
 * A pad as saya_walk_pads takes it: SAYA_PAD_FLAT floats, its id, then SAYA_PAD_BUTTONS button
 * values (0 up to 1 fully down) in the standard layout's order, then SAYA_PAD_AXES stick values
 * (-1 to 1: the left stick's x and y, then the right's, x right and y down).
 */
enum {
    SAYA_PAD_BUTTONS = 17,
    SAYA_PAD_AXES = 4,
    SAYA_PAD_FLAT = 22,
};

/* The standard layout's buttons: their index among a pad's button values. */
enum {
    SAYA_PAD_SOUTH = 0, /* A, Cross */
    SAYA_PAD_EAST = 1,  /* B, Circle */
    SAYA_PAD_WEST = 2,  /* X, Square */
    SAYA_PAD_NORTH = 3, /* Y, Triangle */
    SAYA_PAD_LEFT_SHOULDER = 4,
    SAYA_PAD_RIGHT_SHOULDER = 5,
    SAYA_PAD_LEFT_TRIGGER = 6,
    SAYA_PAD_RIGHT_TRIGGER = 7,
    SAYA_PAD_SELECT = 8, /* Options, Share, View */
    SAYA_PAD_START = 9,  /* Menu, Start */
    SAYA_PAD_LEFT_STICK = 10,
    SAYA_PAD_RIGHT_STICK = 11,
    SAYA_PAD_UP = 12,
    SAYA_PAD_DOWN = 13,
    SAYA_PAD_LEFT = 14,
    SAYA_PAD_RIGHT = 15,
    SAYA_PAD_HOME = 16,
};

/* How the walk smooths the edges of what it draws: saya_walk_start's `antialias`. */
enum {
    SAYA_WALK_MSAA = 0,          /* four samples a pixel: the walk's own */
    SAYA_WALK_TRAA = 1,          /* saya-post's TRAA, each frame blended with those before */
    SAYA_WALK_ANTIALIAS_OFF = 2, /* one sample a pixel */
};

/*
 * Starts the walk drawing to `layer`, a CAMetalLayer (the app's view's layer), whose view is
 * `width` x `height` points at `scale` pixels a point; post-processed unless `post` is false, its
 * edges smoothed as `antialias` says (SAYA_WALK_MSAA and the rest), and `figures` walking its
 * loop (up to 1000). Every pipeline is built before it returns. NULL for `layer` starts one that
 * draws only into captures, for tests. Returns NULL on failure, and saya_walk_last_error says why.
 */
SayaWalk *saya_walk_start(void *layer, float width, float height, float scale, bool post,
                          uint32_t antialias, uint32_t figures);

/*
 * Why the last call that failed on this thread failed, or NULL if none has. Valid until the next
 * failing call on this thread.
 */
const char *saya_walk_last_error(void);

/*
 * Advances to `seconds` and draws a frame: once per display refresh. Returns 1 when this frame was
 * the first on screen (lift the launch cover), 0 otherwise, and -1 if drawing failed
 * (saya_walk_last_error says why). A lost GPU device starts the walk again first.
 */
int32_t saya_walk_frame(SayaWalk *app, double seconds);

/* The view changed size or scale (a rotation, a new screen). */
void saya_walk_resize(SayaWalk *app, float width, float height, float scale);

/*
 * The view's safe area changed: how far in from each edge, in points, it's clear of the notch,
 * the home indicator and the rounded corners (UIView's safeAreaInsets).
 */
void saya_walk_insets(SayaWalk *app, float top, float right, float bottom, float left);

/*
 * A touch, by an id the app keeps for it from began to ended or cancelled, at (`x`, `y`) points in
 * the view: a finger on the left half walks, one on the right half looks round.
 */
void saya_walk_touch(SayaWalk *app, int32_t phase, int32_t id, float x, float y, double seconds);

/*
 * A key on an attached keyboard went down (`down`) or up: `code` is its USB HID usage (UIKey's
 * keyCode), `key` the character it types (13 for Return, 8 or 127 for Backspace, 27 for Escape;
 * 0 for none, as for an arrow or Shift), `modifiers` the SAYA_KEY_ bits. Returns whether it did
 * anything.
 */
bool saya_walk_key(SayaWalk *app, uint32_t code, uint32_t key, bool down, uint32_t modifiers);

/*
 * The connected pads, before each frame: `count` floats, SAYA_PAD_FLAT for each pad. NULL or 0
 * once the last is pulled out.
 */
void saya_walk_pads(SayaWalk *app, const float *values, uint32_t count);

/*
 * The app is stepping back (false: going to the background, a call coming in) or has returned.
 * Keys held as it steps back are let go.
 */
void saya_walk_active(SayaWalk *app, bool active);

/*
 * The device's heat changed (one of the SAYA_HEAT_ codes). False for a code that isn't one.
 */
bool saya_walk_heat(SayaWalk *app, int32_t heat);

/*
 * Where the walker is, into `out`: their eye's x, y and z, their turn and their look up (radians).
 * False for a NULL app or `out`.
 */
bool saya_walk_walker(SayaWalk *app, float *out);

/* Frees text the library gave. NULL does nothing. (The walk gives none.) */
void saya_walk_free_text(char *text);

/* Ends the walk and frees it. NULL does nothing. */
void saya_walk_stop(SayaWalk *app);

#ifdef __cplusplus
}
#endif

#endif /* SAYA_WALK_H */
