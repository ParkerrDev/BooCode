/* A GTK 4 window around the Kern desktop task. Trusted and thin: Kern lays
   out the window, picks what a press hits, applies it and writes the state
   back; this host runs the task for each frame, fills and strokes the rect
   records it prints with Cairo and draws its text runs with Pango, and
   turns a click into a press table appended to the state.

   usage: window DESKTOP STATE [FONT]
   DESKTOP is kern/desktop/build/desktop, STATE a state file such as
   kern/desktop/reference/chat-black.kn (copied, never changed), FONT a font
   file to add for the text runs (the desktop's InterVariable.ttf). */
#include <gtk/gtk.h>
#include <glib/gstdio.h>
#include <fontconfig/fontconfig.h>
#include <math.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

enum { FIELDS = 28, MAX_RECORDS = 65536 };

typedef struct {
    char *desktop;
    char *state;
    char *next;
    char *frame;
    int width, height;
    gboolean stale;
} Host;

static float word(const char *s)
{
    uint32_t u = (uint32_t)strtoul(s, NULL, 10);
    float f;
    memcpy(&f, &u, sizeof f);
    return f;
}

static double encode(double c)
{
    if (c <= 0.0031308)
        return 12.92 * c;
    return 1.055 * pow(c, 1.0 / 2.4) - 0.055;
}

/* Runs the task at the window's size; the state it writes back becomes the
   state. Keeps the frame it printed. */
static void run(Host *h)
{
    char w[32], ht[32];
    g_snprintf(w, sizeof w, "%d", h->width * 1000);
    g_snprintf(ht, sizeof ht, "%d", h->height * 1000);
    char *argv[] = { h->desktop, h->state, h->next, w, ht, NULL };
    char *out = NULL, *err = NULL;
    int status = 0;
    GError *error = NULL;
    if (!g_spawn_sync(NULL, argv, NULL, G_SPAWN_DEFAULT, NULL, NULL, &out, &err, &status, &error)) {
        g_printerr("window: cannot run %s: %s\n", h->desktop, error->message);
        g_error_free(error);
        return;
    }
    if (!g_spawn_check_wait_status(status, NULL)) {
        g_printerr("window: the desktop task failed: %s\n", err ? err : "");
        g_free(out);
        g_free(err);
        return;
    }
    g_free(err);
    if (g_rename(h->next, h->state) != 0)
        g_printerr("window: cannot keep the new state\n");
    g_free(h->frame);
    h->frame = out;
    h->stale = FALSE;
}

static void rounded(cairo_t *cr, double x, double y, double w, double h, const float *r)
{
    double m = fmin(w, h) / 2;
    double tl = fmin(fmax(r[0], 0), m), tr = fmin(fmax(r[1], 0), m);
    double br = fmin(fmax(r[2], 0), m), bl = fmin(fmax(r[3], 0), m);
    cairo_new_sub_path(cr);
    cairo_arc(cr, x + w - tr, y + tr, tr, -G_PI / 2, 0);
    cairo_arc(cr, x + w - br, y + h - br, br, 0, G_PI / 2);
    cairo_arc(cr, x + bl, y + h - bl, bl, G_PI / 2, G_PI);
    cairo_arc(cr, x + tl, y + tl, tl, G_PI, 3 * G_PI / 2);
    cairo_close_path(cr);
}

/* An instance color, premultiplied and encoded, as Cairo's straight one. */
static gboolean source(cairo_t *cr, const float *c, double opacity)
{
    double a = c[3] * opacity;
    if (c[3] <= 0 || a <= 0)
        return FALSE;
    cairo_set_source_rgba(cr, c[0] / c[3], c[1] / c[3], c[2] / c[3], a);
    return TRUE;
}

/* Clips to x0, y0, x1, y1; Kern marks no clip with plus or minus 1e6. */
static void clip_to(cairo_t *cr, const float *c)
{
    double x0 = fmax(c[0], -1e5), y0 = fmax(c[1], -1e5);
    double x1 = fmin(c[2], 1e5), y1 = fmin(c[3], 1e5);
    cairo_rectangle(cr, x0, y0, fmax(x1 - x0, 0), fmax(y1 - y0, 0));
    cairo_clip(cr);
}

/* One rect record: rect, radii, fill, border color, [width, kind, soft,
   opacity], uv, clip. A ring band carries its whole box in uv as
   x0, y0, -x1, y1 and draws only inside its own rect. */
static void rect(cairo_t *cr, const float *f)
{
    const float *box = f, *radii = f + 4, *fill = f + 8, *border = f + 12;
    const float *params = f + 16, *uv = f + 20, *clip = f + 24;
    double x = box[0], y = box[1], w = box[2], h = box[3];
    cairo_save(cr);
    clip_to(cr, clip);
    if (uv[2] < 0) {
        cairo_rectangle(cr, x, y, w, h);
        cairo_clip(cr);
        x = uv[0];
        y = uv[1];
        w = -uv[2] - uv[0];
        h = uv[3] - uv[1];
    }
    double bw = params[0], opacity = params[3];
    if (source(cr, fill, opacity)) {
        rounded(cr, x, y, w, h, radii);
        cairo_fill(cr);
    }
    if (bw > 0 && w > 2 * bw && h > 2 * bw && source(cr, border, opacity)) {
        float inner[4];
        for (int i = 0; i < 4; i++)
            inner[i] = fmaxf(radii[i] - (float)bw, 0);
        cairo_set_fill_rule(cr, CAIRO_FILL_RULE_EVEN_ODD);
        rounded(cr, x, y, w, h, radii);
        rounded(cr, x + bw, y + bw, w - 2 * bw, h - 2 * bw, inner);
        cairo_fill(cr);
    }
    cairo_restore(cr);
}

/* One text run: x, y, width and line height, size, weight, mono, the
   linear color, the clip, then the bytes. */
static void run_text(cairo_t *cr, char **v, int n, const char *text)
{
    if (n < 15 || !g_utf8_validate(text, -1, NULL))
        return;
    double x = word(v[0]), y = word(v[1]), lh = word(v[3]);
    double size = strtol(v[4], NULL, 10) / 1000.0;
    int weight = (int)(strtol(v[5], NULL, 10) / 1000);
    gboolean mono = strtol(v[6], NULL, 10) != 0;
    float clip[4] = { word(v[11]), word(v[12]), word(v[13]), word(v[14]) };
    double a = word(v[10]);
    cairo_save(cr);
    clip_to(cr, clip);
    cairo_set_source_rgba(cr, encode(word(v[7])), encode(word(v[8])), encode(word(v[9])), a);
    PangoLayout *layout = pango_cairo_create_layout(cr);
    PangoFontDescription *font = pango_font_description_new();
    pango_font_description_set_family(font, mono ? "Liberation Mono" : "Inter Variable,Inter");
    pango_font_description_set_absolute_size(font, size * PANGO_SCALE);
    pango_font_description_set_weight(font, (PangoWeight)CLAMP(weight, 100, 1000));
    pango_layout_set_font_description(layout, font);
    pango_layout_set_text(layout, text, -1);
    int tw = 0, th = 0;
    pango_layout_get_pixel_size(layout, &tw, &th);
    cairo_move_to(cr, x, y + (lh - th) / 2);
    pango_cairo_show_layout(cr, layout);
    pango_font_description_free(font);
    g_object_unref(layout);
    cairo_restore(cr);
}

static void line(cairo_t *cr, char *s)
{
    if (s[0] == 'P' && s[1] == '\t') {
        char **v = g_strsplit(s + 2, "\t", FIELDS + 1);
        float f[FIELDS];
        int n = 0;
        while (n < FIELDS && v[n]) {
            f[n] = word(v[n]);
            n++;
        }
        if (n == FIELDS)
            rect(cr, f);
        g_strfreev(v);
    } else if (s[0] == 'T' && s[1] == '\t') {
        char **v = g_strsplit(s + 2, "\t", 16);
        int n = (int)g_strv_length(v);
        if (n == 16)
            run_text(cr, v, 15, v[15]);
        g_strfreev(v);
    }
}

static void draw(GtkDrawingArea *area, cairo_t *cr, int width, int height, gpointer data)
{
    (void)area;
    Host *h = data;
    if (width != h->width || height != h->height || h->stale || !h->frame) {
        h->width = width;
        h->height = height;
        run(h);
    }
    if (!h->frame)
        return;
    char *frame = g_strdup(h->frame);
    int count = 0;
    for (char *s = frame, *e; s && *s && count < MAX_RECORDS; s = e, count++) {
        e = strchr(s, '\n');
        if (e)
            *e++ = 0;
        line(cr, s);
    }
    g_free(frame);
}

/* A click becomes a press at its point, which the next run applies. */
static void released(GtkGestureClick *click, int n, double x, double y, gpointer data)
{
    (void)n;
    Host *h = data;
    FILE *f = fopen(h->state, "a");
    if (!f)
        return;
    fprintf(f, "\ntable press {\n  x y\n  %ld %ld\n}\n", lround(x * 1000), lround(y * 1000));
    fclose(f);
    h->stale = TRUE;
    gtk_widget_queue_draw(gtk_event_controller_get_widget(GTK_EVENT_CONTROLLER(click)));
}

static void activate(GtkApplication *app, gpointer data)
{
    Host *h = data;
    GtkWidget *window = gtk_application_window_new(app);
    gtk_window_set_title(GTK_WINDOW(window), "P3 Code (Kern)");
    gtk_window_set_default_size(GTK_WINDOW(window), 1420, 900);
    GtkWidget *area = gtk_drawing_area_new();
    gtk_drawing_area_set_draw_func(GTK_DRAWING_AREA(area), draw, h, NULL);
    GtkGesture *click = gtk_gesture_click_new();
    g_signal_connect(click, "released", G_CALLBACK(released), h);
    gtk_widget_add_controller(area, GTK_EVENT_CONTROLLER(click));
    gtk_window_set_child(GTK_WINDOW(window), area);
    gtk_window_present(GTK_WINDOW(window));
}

int main(int argc, char **argv)
{
    if (argc < 3) {
        g_printerr("usage: window DESKTOP STATE [FONT]\n");
        return 2;
    }
    if (argc > 3 && !FcConfigAppFontAddFile(FcConfigGetCurrent(), (const FcChar8 *)argv[3]))
        g_printerr("window: cannot add the font %s\n", argv[3]);
    char *dir = g_dir_make_tmp("p3-kern-XXXXXX", NULL);
    char *text = NULL;
    gsize size = 0;
    if (!dir || !g_file_get_contents(argv[2], &text, &size, NULL)) {
        g_printerr("window: cannot read %s\n", argv[2]);
        return 1;
    }
    Host h = { .desktop = argv[1], .stale = TRUE };
    h.state = g_build_filename(dir, "state.kn", NULL);
    h.next = g_build_filename(dir, "next.kn", NULL);
    if (!g_file_set_contents(h.state, text, (gssize)size, NULL))
        return 1;
    g_free(text);
    GtkApplication *app = gtk_application_new("dev.p3.kern.desktop", G_APPLICATION_NON_UNIQUE);
    g_signal_connect(app, "activate", G_CALLBACK(activate), &h);
    char *args[] = { argv[0], NULL };
    int status = g_application_run(G_APPLICATION(app), 1, args);
    g_object_unref(app);
    g_unlink(h.state);
    g_unlink(h.next);
    g_rmdir(dir);
    return status;
}
