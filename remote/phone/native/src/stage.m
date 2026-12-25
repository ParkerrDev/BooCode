// The tab bar, and the sheets and alerts that come over a page.
#import "boo.h"

/// The system's tab bar over the page. Its own pages are empty and clear: the
/// app draws the page under it, so only the bar takes touches.
@interface BooTabs () <UITabBarControllerDelegate>
@end

@implementation BooTabs {
    UITabBarController *_tabs;
    NSArray<BooSpec *> *_all;
    BooSpec *_last;
}

- (instancetype)initWithFrame:(CGRect)frame {
    self = [super initWithFrame:frame];
    _tabs = [UITabBarController new];
    _tabs.delegate = self;
    // Wide windows would put the bar at the top, over the page's own title.
    _tabs.traitOverrides.horizontalSizeClass = UIUserInterfaceSizeClassCompact;
    _tabs.view.backgroundColor = UIColor.clearColor;
    [self addSubview:_tabs.view];
    return self;
}

- (void)didMoveToWindow {
    [super didMoveToWindow];
    UIViewController *owner = self.window ? BooOwner(self) : nil;
    if (owner == _tabs.parentViewController) return;
    if (_tabs.parentViewController) {
        [_tabs willMoveToParentViewController:nil];
        [_tabs removeFromParentViewController];
    }
    if (!owner) return;
    [owner addChildViewController:_tabs];
    [_tabs didMoveToParentViewController:owner];
}

- (void)layoutSubviews {
    [super layoutSubviews];
    _tabs.view.frame = self.bounds;
}

- (UIView *)hitTest:(CGPoint)point withEvent:(UIEvent *)event {
    UIView *hit = [super hitTest:point withEvent:event];
    return [hit isDescendantOfView:_tabs.tabBar] ? hit : nil;
}

static UIViewController *blank(void) {
    UIViewController *page = [UIViewController new];
    page.view.backgroundColor = UIColor.clearColor;
    page.view.accessibilityElementsHidden = YES;
    return page;
}

- (UITab *)tab:(BooSpec *)spec API_AVAILABLE(ios(18.0)) {
    NSString *key = BooText(spec, @"key") ?: @"", *name = BooText(spec, @"label") ?: @"";
    UIViewController *page = blank();
    if (BooFlag(spec, @"apart")) {
        if (@available(iOS 27.0, *)) {
            // A plain tab is set apart by its identifier there.
        } else if (@available(iOS 26.0, *)) {
            UISearchTab *tab = [[UISearchTab alloc] initWithViewControllerProvider:^(UITab *one) { return page; }];
            tab.title = name;
            tab.image = BooSymbol(spec);
            tab.userInfo = key;
            return tab;
        }
    }
    UITab *tab = [[UITab alloc] initWithTitle:name
                                        image:BooSymbol(spec)
                                   identifier:key
                       viewControllerProvider:^(UITab *one) { return page; }];
    tab.userInfo = key;
    tab.accessibilityIdentifier = key;
    return tab;
}

- (void)build {
    if (@available(iOS 18.0, *)) {
        NSMutableArray<UITab *> *tabs = [NSMutableArray array];
        NSString *apart = nil;
        for (BooSpec *spec in _all) {
            [tabs addObject:[self tab:spec]];
            if (BooFlag(spec, @"apart")) apart = BooText(spec, @"key");
        }
        _tabs.tabs = tabs;
        if (@available(iOS 27.0, *)) _tabs.prominentTabIdentifier = apart;
        return;
    }
    NSMutableArray<UIViewController *> *pages = [NSMutableArray array];
    for (BooSpec *spec in _all) {
        UIViewController *page = blank();
        page.tabBarItem = [[UITabBarItem alloc] initWithTitle:BooText(spec, @"label") image:BooSymbol(spec) tag:0];
        page.tabBarItem.accessibilityIdentifier = BooText(spec, @"key");
        [pages addObject:page];
    }
    _tabs.viewControllers = pages;
}

/// Pressing a tab, or letting go of the lens over one, asks the app. The app
/// answers with a new description.
- (void)say:(NSUInteger)index {
    if (index < _all.count) BooSay(BooText(_all[index], @"key") ?: @"", @"");
}

- (BOOL)tabBarController:(UITabBarController *)bar shouldSelectTab:(UITab *)tab API_AVAILABLE(ios(18.0)) {
    NSUInteger index = [bar.tabs indexOfObject:tab];
    [self say:index];
    return index < _all.count && !BooFlag(_all[index], @"apart");
}

- (BOOL)tabBarController:(UITabBarController *)bar shouldSelectViewController:(UIViewController *)page {
    if (@available(iOS 18.0, *)) return YES;
    NSUInteger index = [bar.viewControllers indexOfObject:page];
    [self say:index];
    return index < _all.count && !BooFlag(_all[index], @"apart");
}

- (void)show:(BooSpec *)spec {
    if ([spec isEqualToDictionary:_last]) return;
    NSArray<BooSpec *> *all = BooList(spec, @"items");
    NSArray *keys = [all valueForKey:@"key"];
    BOOL same = [keys isEqualToArray:[_all valueForKey:@"key"] ?: @[]];
    _all = all;
    _last = spec;
    if (!same) [self build];
    for (NSUInteger i = 0; i < all.count; i++) {
        if (BooFlag(all[i], @"ticked") && _tabs.selectedIndex != i) _tabs.selectedIndex = i;
    }
}
@end

/// A sheet with a list in it. The system sizes, drags and closes it.
@interface BooSheet : UINavigationController
@property (nonatomic, readonly) NSString *name;
- (void)show:(BooSpec *)spec;
@end

@implementation BooSheet {
    BooTable *_table;
    UIViewController *_page;
    NSArray<BooSpec *> *_ends;
}

- (instancetype)initWithSpec:(BooSpec *)spec {
    UIViewController *page = [UIViewController new];
    self = [super initWithRootViewController:page];
    _page = page;
    _name = BooText(spec, @"key");
    _table = [BooTable new];
    page.view = _table;
    if (@available(iOS 26.0, *)) _table.backgroundColor = UIColor.clearColor;
    page.navigationItem.leftBarButtonItem = [[UIBarButtonItem alloc]
        initWithBarButtonSystemItem:UIBarButtonSystemItemClose target:self action:@selector(close)];
    self.modalPresentationStyle = UIModalPresentationPageSheet;
    UISheetPresentationController *sheet = self.sheetPresentationController;
    sheet.detents = @[ UISheetPresentationControllerDetent.mediumDetent, UISheetPresentationControllerDetent.largeDetent ];
    sheet.prefersGrabberVisible = YES;
    [self show:spec];
    return self;
}

- (void)close {
    BooSay(@"close-sheet", @"");
}

- (void)show:(BooSpec *)spec {
    _page.navigationItem.title = BooText(spec, @"title");
    NSArray<BooSpec *> *ends = BooList(spec, @"trailing");
    if (![ends isEqualToArray:_ends]) {
        _ends = ends;
        NSMutableArray *all = [NSMutableArray array];
        for (BooSpec *end in ends) {
            NSString *key = BooText(end, @"key") ?: @"";
            UIAction *act = [UIAction actionWithTitle:BooText(end, @"label") ?: @""
                                                image:nil
                                           identifier:nil
                                              handler:^(UIAction *one) { BooSay(key, @""); }];
            UIBarButtonItem *item = [[UIBarButtonItem alloc] initWithPrimaryAction:act];
            item.style = UIBarButtonItemStyleDone;
            item.accessibilityIdentifier = key;
            [all addObject:item];
        }
        _page.navigationItem.rightBarButtonItems = all;
    }
    [_table show:spec];
}
@end

/// Keeps what is over the page as the app last described it. UIKit shows one
/// thing at a time and takes a moment for each change, so this waits its turn.
@interface BooStage : NSObject <UIAdaptivePresentationControllerDelegate>
@property (nonatomic) BooSpec *wanted;
@end

@implementation BooStage {
    UIViewController *_shown;
    NSString *_key;
    BOOL _waiting;
    int _tries;
}

+ (BooStage *)only {
    static BooStage *one;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ one = [BooStage new]; });
    return one;
}

- (UIViewController *)root {
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        if ([scene isKindOfClass:UIWindowScene.class]) return ((UIWindowScene *)scene).keyWindow.rootViewController;
    }
    return nil;
}

- (void)later {
    if (_waiting || _tries >= 100) return;
    _waiting = YES;
    _tries += 1;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 100 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
        self->_waiting = NO;
        [self settle];
    });
}

- (void)settle {
    UIViewController *root = [self root];
    UIViewController *over = root.presentedViewController;
    if (_shown && over != _shown) _shown = nil;
    NSString *key = BooText(_wanted, @"key");
    if (_shown && !_shown.isBeingDismissed && [key isEqualToString:_key]) {
        if ([_shown isKindOfClass:BooSheet.class]) [(BooSheet *)_shown show:_wanted];
        return;
    }
    if (_shown) {
        // An alert closes itself after a tap. Asking twice does no harm.
        if (!_shown.isBeingDismissed) [_shown dismissViewControllerAnimated:YES completion:nil];
        [self later];
        return;
    }
    if (!key) return;
    if (!root.view.window || over) {
        [self later];
        return;
    }
    BOOL alert = [BooText(_wanted, @"kind") isEqualToString:@"alert"];
    _key = key;
    _shown = alert ? [self alert:_wanted] : [[BooSheet alloc] initWithSpec:_wanted];
    if (!alert) _shown.presentationController.delegate = self;
    [root presentViewController:_shown animated:YES completion:nil];
}

- (UIAlertController *)alert:(BooSpec *)spec {
    UIAlertController *alert = [UIAlertController alertControllerWithTitle:BooText(spec, @"title")
                                                                   message:BooText(spec, @"message")
                                                            preferredStyle:UIAlertControllerStyleAlert];
    BooSpec *field = BooPart(spec, @"field");
    if (field) [alert addTextFieldWithConfigurationHandler:^(UITextField *input) {
        input.text = BooText(field, @"text");
        input.placeholder = BooText(field, @"hint");
        input.accessibilityIdentifier = BooText(field, @"key");
        input.clearButtonMode = UITextFieldViewModeWhileEditing;
        input.autocapitalizationType = UITextAutocapitalizationTypeSentences;
    }];
    __weak UIAlertController *weak = alert;
    for (BooSpec *item in BooList(spec, @"items")) {
        NSString *key = BooText(item, @"key") ?: @"", *style = BooText(item, @"style");
        UIAlertActionStyle kind = [style isEqualToString:@"cancel"] ? UIAlertActionStyleCancel
            : BooFlag(item, @"danger") ? UIAlertActionStyleDestructive : UIAlertActionStyleDefault;
        UIAlertAction *act = [UIAlertAction actionWithTitle:BooText(item, @"label")
                                                      style:kind
                                                    handler:^(UIAlertAction *one) {
            BooSay(key, weak.textFields.firstObject.text ?: @"");
        }];
        [alert addAction:act];
        if ([style isEqualToString:@"main"]) alert.preferredAction = act;
    }
    return alert;
}

/// The person pulled the sheet down.
- (void)presentationControllerDidDismiss:(UIPresentationController *)gone {
    if (gone.presentedViewController != _shown) return;
    _shown = nil;
    BooSay(@"close-sheet", @"");
}

- (void)setWanted:(BooSpec *)wanted {
    _wanted = wanted;
    _tries = 0;
    [self settle];
}
@end

void boo_native_present(const char *json) {
    NSData *data = json ? [NSData dataWithBytes:json length:strlen(json)] : nil;
    id spec = data.length ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil;
    BooSpec *wanted = [spec isKindOfClass:NSDictionary.class] ? spec : nil;
    // The page is being drawn now. A sheet asks it about its size, so it waits.
    dispatch_async(dispatch_get_main_queue(), ^{ BooStage.only.wanted = wanted; });
}
