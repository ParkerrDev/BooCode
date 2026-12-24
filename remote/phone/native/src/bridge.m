// The door between the app and UIKit: places, events and what VoiceOver reads.
#import "boo.h"
#import <objc/runtime.h>

static void (*listener)(const char *, const char *);

void BooSay(NSString *key, NSString *value) {
    if (listener) listener(key.UTF8String ?: "", value.UTF8String ?: "");
}

NSString *BooText(BooSpec *spec, NSString *key) {
    id value = spec[key];
    return [value isKindOfClass:NSString.class] && [value length] ? value : nil;
}

double BooNumber(BooSpec *spec, NSString *key) {
    id value = spec[key];
    return [value isKindOfClass:NSNumber.class] ? [value doubleValue] : 0;
}

BOOL BooFlag(BooSpec *spec, NSString *key) {
    return BooNumber(spec, key) != 0;
}

NSArray<BooSpec *> *BooList(BooSpec *spec, NSString *key) {
    id value = spec[key];
    return [value isKindOfClass:NSArray.class] ? value : @[];
}

BooSpec *BooPart(BooSpec *spec, NSString *key) {
    id value = spec[key];
    return [value isKindOfClass:NSDictionary.class] ? value : nil;
}

UIColor *BooColor(BooSpec *spec, NSString *key) {
    NSString *hex = BooText(spec, key);
    unsigned int all = 0;
    if (hex.length != 6 || ![[NSScanner scannerWithString:hex] scanHexInt:&all]) return nil;
    return [UIColor colorWithRed:((all >> 16) & 255) / 255.0
                           green:((all >> 8) & 255) / 255.0
                            blue:(all & 255) / 255.0
                           alpha:1];
}

UIImage *BooSymbol(BooSpec *spec) {
    NSString *name = BooText(spec, @"symbol");
    return name ? [UIImage systemImageNamed:name] : nil;
}

UIViewController *BooOwner(UIView *view) {
    UIResponder *next = view.nextResponder;
    for (int i = 0; i < 64 && next; i++, next = next.nextResponder) {
        if ([next isKindOfClass:UIViewController.class]) return (UIViewController *)next;
    }
    return nil;
}

void BooFocus(UIView *field, int tries) {
    __weak UIView *weak = field;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 30 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
        UIView *now = weak;
        if (!now || (now.window && [now becomeFirstResponder]) || tries <= 0) return;
        BooFocus(now, tries - 1);
    });
}

/// Fills a place. Touches beside its control go on to the page under it.
/// The place is a little larger than the control, so glass that swells or
/// casts a shadow is not cut off.
@interface BooHolder : UIView
@property (nonatomic) NSString *name;
@property (nonatomic) NSString *kind;
@property (nonatomic) UIView<BooControl> *control;
@property (nonatomic) CGFloat bleed;
@end

@implementation BooHolder
- (UIView *)hitTest:(CGPoint)point withEvent:(UIEvent *)event {
    UIView *hit = [super hitTest:point withEvent:event];
    return hit == self ? nil : hit;
}

- (void)didMoveToWindow {
    [super didMoveToWindow];
    if (self.window) BooLiftCards(self);
}

- (void)layoutSubviews {
    [super layoutSubviews];
    _control.frame = CGRectInset(self.bounds, _bleed, _bleed);
}
@end

static NSMapTable<NSString *, BooHolder *> *holders(void) {
    static NSMapTable *all;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ all = [NSMapTable strongToWeakObjectsMapTable]; });
    return all;
}

static UIView<BooControl> *control(NSString *kind) {
    NSDictionary<NSString *, Class> *kinds = @{
        @"button" : BooButton.class,
        @"nav" : BooNav.class,
        @"tabs" : BooTabs.class,
        @"segments" : BooSegments.class,
        @"pills" : BooPills.class,
        @"bar" : BooBar.class,
        @"composer" : BooComposer.class,
        @"list" : BooTable.class,
        @"search" : BooFind.class,
    };
    return [kinds[kind] new];
}

static BooSpec *parse(const char *json) {
    NSData *data = json ? [NSData dataWithBytes:json length:strlen(json)] : nil;
    id spec = data.length ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil;
    return [spec isKindOfClass:NSDictionary.class] ? spec : nil;
}

void boo_native_put(void *place, const char *name, const char *json) {
    BooSpec *spec = parse(json);
    UIView *view = (__bridge UIView *)place;
    if (!NSThread.isMainThread || !spec || !view || !name) return;
    NSString *key = @(name), *kind = BooText(spec, @"kind") ?: @"";
    BooHolder *holder = [holders() objectForKey:key];
    if (holder.superview != view) {
        holder = [[BooHolder alloc] initWithFrame:view.bounds];
        holder.name = key;
        [view addSubview:holder];
        [holders() setObject:holder forKey:key];
    }
    if (![holder.kind isEqualToString:kind]) {
        [holder.control removeFromSuperview];
        holder.kind = kind;
        holder.control = control(kind);
        if (holder.control) [holder addSubview:holder.control];
    }
    holder.bleed = BooNumber(spec, @"bleed");
    [holder setNeedsLayout];
    [holder.control show:spec];
}

static UIWindow *window(void) {
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        if ([scene isKindOfClass:UIWindowScene.class]) return ((UIWindowScene *)scene).keyWindow;
    }
    return nil;
}

// Both of these change things that call back into the page, so they wait until
// the page is no longer being drawn.
void boo_native_look(uint8_t style, uint32_t tint) {
    dispatch_async(dispatch_get_main_queue(), ^{
        UIWindow *all = window();
        all.overrideUserInterfaceStyle = (UIUserInterfaceStyle)style;
        all.tintColor = BooColor(@{@"tint" : [NSString stringWithFormat:@"%06x", tint]}, @"tint");
    });
}

void boo_native_blur(void) {
    dispatch_async(dispatch_get_main_queue(), ^{ [window() endEditing:YES]; });
}

bool boo_native_glass(void) {
    if (@available(iOS 26.0, *)) return true;
    return false;
}

/// Rune lists what VoiceOver reads and knows a hosted view only as an empty
/// group. Put the control where that group stands.
static void readControls(void) {
    Class page = NSClassFromString(@"RuneView");
    Method method = page ? class_getInstanceMethod(page, @selector(accessibilityElements)) : NULL;
    if (!method) return;
    typedef NSArray *(*Read)(id, SEL);
    Read before = (Read)method_getImplementation(method);
    IMP after = imp_implementationWithBlock(^NSArray *(UIView *view) {
        NSArray *drawn = before(view, @selector(accessibilityElements));
        NSMutableArray *all = [NSMutableArray arrayWithCapacity:drawn.count];
        for (id one in drawn) {
            NSString *name = [one respondsToSelector:@selector(accessibilityIdentifier)]
                ? [one accessibilityIdentifier] : nil;
            BooHolder *holder = name ? [holders() objectForKey:name] : nil;
            if (!holder) [all addObject:one];
            else if (holder.window) [all addObject:holder];
        }
        return all;
    });
    method_setImplementation(method, after);
}

void boo_native_start(void (*said)(const char *, const char *)) {
    static dispatch_once_t once;
    listener = said;
    dispatch_once(&once, ^{ readControls(); });
}
