// Buttons, menus, and the bars they stand in.
#import "boo.h"

static UIMenuElement *entry(BooSpec *item) {
    NSArray *inner = BooList(item, @"menu");
    if (inner.count) {
        UIMenu *whole = BooMenu(inner);
        UIMenu *menu = [UIMenu menuWithTitle:BooText(item, @"label") ?: @""
                                       image:BooSymbol(item)
                                  identifier:nil
                                     options:0
                                    children:whole.children];
        menu.subtitle = BooText(item, @"detail");
        return menu;
    }
    NSString *key = BooText(item, @"key") ?: @"";
    UIAction *action = [UIAction actionWithTitle:BooText(item, @"label") ?: @""
                                           image:BooSymbol(item)
                                      identifier:nil
                                         handler:^(UIAction *one) { BooSay(key, @""); }];
    action.subtitle = BooText(item, @"detail");
    action.state = BooFlag(item, @"ticked") ? UIMenuElementStateOn : UIMenuElementStateOff;
    if (BooFlag(item, @"danger")) action.attributes |= UIMenuElementAttributesDestructive;
    if (BooFlag(item, @"off")) action.attributes |= UIMenuElementAttributesDisabled;
    return action;
}

UIMenu *BooMenu(NSArray<BooSpec *> *sections) {
    NSMutableArray<UIMenuElement *> *all = [NSMutableArray array];
    for (BooSpec *section in sections) {
        NSMutableArray<UIMenuElement *> *rows = [NSMutableArray array];
        for (BooSpec *item in BooList(section, @"items")) [rows addObject:entry(item)];
        [all addObject:[UIMenu menuWithTitle:BooText(section, @"title") ?: @""
                                       image:nil
                                  identifier:nil
                                     options:UIMenuOptionsDisplayInline
                                    children:rows]];
    }
    return [UIMenu menuWithChildren:all];
}

static UIButtonConfiguration *configuration(NSString *style) {
    if (@available(iOS 26.0, *)) {
        if ([style isEqualToString:@"glass"]) return UIButtonConfiguration.glassButtonConfiguration;
        if ([style isEqualToString:@"prominent"]) return UIButtonConfiguration.prominentGlassButtonConfiguration;
    }
    if ([style isEqualToString:@"prominent"] || [style isEqualToString:@"filled"])
        return UIButtonConfiguration.filledButtonConfiguration;
    if ([style isEqualToString:@"glass"] || [style isEqualToString:@"gray"])
        return UIButtonConfiguration.grayButtonConfiguration;
    return UIButtonConfiguration.plainButtonConfiguration;
}

void BooDress(UIButton *button, BooSpec *item) {
    NSString *style = BooText(item, @"style"), *title = BooText(item, @"title");
    UIButtonConfiguration *look = configuration(style);
    look.title = title;
    look.subtitle = BooText(item, @"detail");
    look.titleLineBreakMode = NSLineBreakByTruncatingTail;
    look.subtitleLineBreakMode = NSLineBreakByTruncatingTail;
    look.image = BooSymbol(item);
    look.imagePadding = 6;
    look.cornerStyle = UIButtonConfigurationCornerStyleCapsule;
    look.showsActivityIndicator = BooFlag(item, @"busy");
    look.baseForegroundColor = BooColor(item, @"ink");
    UIColor *tint = BooColor(item, @"tint");
    if (tint && !([style isEqualToString:@"plain"] || [style isEqualToString:@"glass"]))
        look.baseBackgroundColor = tint;
    if (BooFlag(item, @"small")) {
        look.buttonSize = UIButtonConfigurationSizeSmall;
        if (title) look.contentInsets = NSDirectionalEdgeInsetsMake(0, 12, 0, 12);
        look.titleTextAttributesTransformer = ^(NSDictionary<NSAttributedStringKey, id> *now) {
            NSMutableDictionary *next = [now mutableCopy];
            next[NSFontAttributeName] = [UIFont preferredFontForTextStyle:UIFontTextStyleSubheadline];
            return next;
        };
    }
    if (BooFlag(item, @"wide")) {
        look.titleTextAttributesTransformer = ^(NSDictionary<NSAttributedStringKey, id> *now) {
            NSMutableDictionary *next = [now mutableCopy];
            next[NSFontAttributeName] = [UIFont preferredFontForTextStyle:UIFontTextStyleHeadline];
            return next;
        };
    }
    if (!title) look.contentInsets = NSDirectionalEdgeInsetsZero;
    NSArray *menu = BooList(item, @"menu");
    look.indicator = menu.count && title ? UIButtonConfigurationIndicatorPopup : UIButtonConfigurationIndicatorNone;
    look.preferredSymbolConfigurationForImage = title
        ? [UIImageSymbolConfiguration configurationWithTextStyle:UIFontTextStyleSubheadline]
        : [UIImageSymbolConfiguration configurationWithTextStyle:UIFontTextStyleBody
                                                             scale:BooFlag(item, @"small") ? UIImageSymbolScaleSmall
                                                                                           : UIImageSymbolScaleLarge];
    if (BooFlag(item, @"dot")) {
        UIColor *ink = look.baseForegroundColor;
        look.baseForegroundColor = nil;
        look.image = [look.image imageWithTintColor:ink ?: UIColor.labelColor
                                      renderingMode:UIImageRenderingModeAlwaysOriginal];
        look.preferredSymbolConfigurationForImage = [UIImageSymbolConfiguration configurationWithPointSize:8];
    }
    button.configuration = look;
    button.enabled = !BooFlag(item, @"off");
    button.menu = menu.count ? BooMenu(menu) : nil;
    button.showsMenuAsPrimaryAction = menu.count > 0;
    button.accessibilityLabel = BooText(item, @"label") ?: title;
    button.accessibilityIdentifier = BooText(item, @"key");
    button.showsLargeContentViewer = !title;
    button.largeContentTitle = BooText(item, @"label");
    button.largeContentImage = look.image;
}

@implementation BooButton {
    BooSpec *_item;
}

- (instancetype)initWithFrame:(CGRect)frame {
    self = [super initWithFrame:frame];
    [self addInteraction:[UILargeContentViewerInteraction new]];
    [self addTarget:self action:@selector(tapped) forControlEvents:UIControlEventPrimaryActionTriggered];
    // A menu may want fresh choices. It is updated in place when they come.
    [self addTarget:self action:@selector(opened) forControlEvents:UIControlEventMenuActionTriggered];
    return self;
}

/// A finger needs 44 points, also where the button looks smaller.
- (BOOL)pointInside:(CGPoint)point withEvent:(UIEvent *)event {
    CGFloat wide = MAX(0, 44 - CGRectGetWidth(self.bounds)) / 2;
    CGFloat tall = MAX(0, 44 - CGRectGetHeight(self.bounds)) / 2;
    return CGRectContainsPoint(CGRectInset(self.bounds, -wide, -tall), point);
}

- (void)tapped {
    if (!self.menu) BooSay(BooText(_item, @"key") ?: @"", @"");
}

- (void)opened {
    NSString *key = BooText(_item, @"opens");
    if (key) BooSay(key, @"");
}

- (void)show:(BooSpec *)spec {
    BooSpec *item = BooPart(spec, @"item") ?: spec;
    if ([item isEqualToDictionary:_item]) return;
    _item = item;
    BooDress(self, item);
    UIMenu *fresh = self.menu;
    if (fresh) [self.contextMenuInteraction updateVisibleMenuWithBlock:^UIMenu *(UIMenu *open) {
        return open.children.count == fresh.children.count ? fresh : open;
    }];
}
@end

/// Holds the search field in line with the bar's buttons. By itself the field
/// takes the bar's whole height, and the buttons only the upper 44 points.
@interface BooFindPlace : UIView
@end

@implementation BooFindPlace
- (void)layoutSubviews {
    [super layoutSubviews];
    self.subviews.firstObject.frame = self.bounds;
}
@end

/// The system's own navigation bar. It groups the buttons beside each other in
/// one piece of glass and puts the title between them.
@implementation BooNav {
    UINavigationBar *_bar;
    UINavigationItem *_item;
    BooFind *_search;
    BooFindPlace *_place;
    BooButton *_middle;
}

- (instancetype)initWithFrame:(CGRect)frame {
    self = [super initWithFrame:frame];
    _bar = [UINavigationBar new];
    UINavigationBarAppearance *clear = [UINavigationBarAppearance new];
    [clear configureWithTransparentBackground];
    _bar.standardAppearance = clear;
    _bar.scrollEdgeAppearance = clear;
    _item = [UINavigationItem new];
    _bar.items = @[ _item ];
    [self addSubview:_bar];
    return self;
}

- (UIView *)hitTest:(CGPoint)point withEvent:(UIEvent *)event {
    UIView *hit = [super hitTest:point withEvent:event];
    for (UIView *view = hit; view && view != _bar; view = view.superview) {
        if ([view isKindOfClass:UIControl.class] || [view isKindOfClass:UISearchBar.class]) return hit;
        if (view.gestureRecognizers.count || view.interactions.count) return hit;
    }
    return nil;
}

- (void)layoutSubviews {
    [super layoutSubviews];
    // Without a navigation controller the bar keeps its buttons 8 points from
    // the edge of the screen, and of a page that slides in on one side only.
    // This far in it adds nothing, and the buttons stand where Apple's do.
    _bar.frame = CGRectInset(self.bounds, 16, 0);
}

- (UIBarButtonItem *)button:(BooSpec *)spec {
    NSString *key = BooText(spec, @"key") ?: @"";
    NSArray *menu = BooList(spec, @"menu");
    UIAction *action = [UIAction actionWithTitle:BooText(spec, @"title") ?: @""
                                           image:BooSymbol(spec)
                                      identifier:nil
                                         handler:^(UIAction *one) { BooSay(key, @""); }];
    UIBarButtonItem *item = menu.count
        ? [[UIBarButtonItem alloc] initWithTitle:BooText(spec, @"title")
                                           image:BooSymbol(spec)
                                          target:nil
                                          action:nil
                                            menu:BooMenu(menu)]
        : [[UIBarButtonItem alloc] initWithPrimaryAction:action];
    item.accessibilityLabel = BooText(spec, @"label");
    item.accessibilityIdentifier = key;
    item.enabled = !BooFlag(spec, @"off");
    item.tintColor = BooColor(spec, @"ink") ?: UIColor.labelColor;
    if (@available(iOS 26.0, *)) {
        NSString *count = BooText(spec, @"badge");
        item.identifier = key;
        item.badge = count ? [UIBarButtonItemBadge badgeWithString:count] : nil;
        if ([BooText(spec, @"style") isEqualToString:@"prominent"]) {
            item.style = UIBarButtonItemStyleProminent;
            item.tintColor = BooColor(spec, @"tint");
        }
    }
    return item;
}

- (NSArray<UIBarButtonItem *> *)buttons:(NSArray<BooSpec *> *)specs {
    NSMutableArray *all = [NSMutableArray array];
    for (BooSpec *spec in specs) [all addObject:[self button:spec]];
    return all;
}

- (void)title:(BooSpec *)spec {
    NSString *under = BooText(spec, @"subtitle");
    NSArray *menu = BooList(spec, @"menu");
    _item.title = BooText(spec, @"title");
    _item.titleMenuProvider = menu.count ? ^UIMenu *(NSArray<UIMenuElement *> *given) { return BooMenu(menu); } : nil;
    if (@available(iOS 26.0, *)) {
        NSMutableAttributedString *line = under ? [[NSMutableAttributedString alloc] initWithString:under] : nil;
        UIColor *tone = BooColor(spec, @"tone");
        NSUInteger toned = MIN((NSUInteger)BooNumber(spec, @"toned"), under.length);
        if (tone) [line addAttribute:NSForegroundColorAttributeName value:tone range:NSMakeRange(0, toned)];
        _item.attributedSubtitle = line;
    } else {
        _item.prompt = nil;
    }
}

- (void)show:(BooSpec *)spec {
    [self title:spec];
    _item.leftBarButtonItems = [self buttons:BooList(spec, @"leading")];
    // UIKit counts these from the edge.
    NSArray *trailing = [self buttons:BooList(spec, @"trailing")];
    _item.rightBarButtonItems = trailing.reverseObjectEnumerator.allObjects;
    BooSpec *search = BooPart(spec, @"search"), *middle = BooPart(spec, @"middle");
    if (search && !_search) {
        _search = [BooFind new];
        _place = [BooFindPlace new];
        [_place addSubview:_search];
        // As wide as the bar lets it be.
        _place.translatesAutoresizingMaskIntoConstraints = NO;
        NSLayoutConstraint *wide = [_place.widthAnchor constraintEqualToConstant:2000];
        wide.priority = UILayoutPriorityDefaultLow;
        wide.active = YES;
        [_place.heightAnchor constraintEqualToConstant:44].active = YES;
    }
    if (middle && !_middle) _middle = [BooButton new];
    if (search) [_search show:search];
    if (middle) [_middle show:middle];
    UIView *stands = search ? _place : middle ? _middle : nil;
    if (_item.titleView != stands) _item.titleView = stands;
}
@end

@implementation BooFind {
    NSString *_key;
    NSInteger _typed, _focus;
}

- (instancetype)initWithFrame:(CGRect)frame {
    self = [super initWithFrame:frame];
    self.searchBarStyle = UISearchBarStyleMinimal;
    self.searchTextField.autocorrectionType = UITextAutocorrectionTypeNo;
    self.searchTextField.returnKeyType = UIReturnKeyDone;
    [self.searchTextField addTarget:self action:@selector(typed) forControlEvents:UIControlEventEditingChanged];
    [self.searchTextField addTarget:self action:@selector(done) forControlEvents:UIControlEventEditingDidEndOnExit];
    return self;
}

- (void)done {
}

- (void)show:(BooSpec *)spec {
    BooSpec *field = BooPart(spec, @"field") ?: spec;
    _key = BooText(field, @"key");
    self.placeholder = BooText(field, @"label");
    self.searchTextField.accessibilityLabel = self.placeholder;
    self.searchTextField.accessibilityIdentifier = BooText(field, @"name");
    NSString *text = BooText(field, @"text") ?: @"";
    if (_typed == (NSInteger)BooNumber(field, @"seen") && ![self.text isEqualToString:text]) self.text = text;
    NSInteger focus = (NSInteger)BooNumber(field, @"focus");
    if (focus == _focus) return;
    _focus = focus;
    BooFocus(self, 40);
}

- (void)typed {
    _typed += 1;
    BooSay(_key ?: @"", [NSString stringWithFormat:@"%ld\n%@", (long)_typed, self.text ?: @""]);
}
@end

@implementation BooSegments {
    NSArray<BooSpec *> *_all;
}

- (instancetype)initWithFrame:(CGRect)frame {
    self = [super initWithFrame:frame];
    [self addTarget:self action:@selector(picked) forControlEvents:UIControlEventValueChanged];
    return self;
}

- (void)picked {
    if (self.selectedSegmentIndex < 0 || self.selectedSegmentIndex >= (NSInteger)_all.count) return;
    BooSay(BooText(_all[(NSUInteger)self.selectedSegmentIndex], @"key") ?: @"", @"");
}

- (void)show:(BooSpec *)spec {
    NSArray<BooSpec *> *all = BooList(spec, @"items");
    if (all.count != _all.count) {
        [self removeAllSegments];
        for (BooSpec *item in all)
            [self insertSegmentWithTitle:BooText(item, @"label") atIndex:self.numberOfSegments animated:NO];
    }
    _all = all;
    NSInteger now = UISegmentedControlNoSegment;
    for (NSUInteger i = 0; i < all.count; i++) {
        if (BooFlag(all[i], @"ticked")) now = (NSInteger)i;
    }
    if (self.selectedSegmentIndex != now) self.selectedSegmentIndex = now;
}
@end

/// Glass that merges where its pieces meet, or nothing on an older system,
/// whose buttons bring their own background.
static UIVisualEffectView *container(CGFloat spacing) {
    UIVisualEffectView *view = [UIVisualEffectView new];
    if (@available(iOS 26.0, *)) {
        UIGlassContainerEffect *glass = [UIGlassContainerEffect new];
        glass.spacing = spacing;
        view.effect = glass;
    }
    return view;
}

/// Filters in a row that scrolls sideways when they do not fit.
@implementation BooPills {
    UIVisualEffectView *_glass;
    UIStackView *_row;
    NSMutableArray<BooButton *> *_buttons;
}

- (instancetype)initWithFrame:(CGRect)frame {
    self = [super initWithFrame:frame];
    self.showsHorizontalScrollIndicator = NO;
    self.alwaysBounceHorizontal = YES;
    self.clipsToBounds = NO;
    self.scrollsToTop = NO;
    self.contentInsetAdjustmentBehavior = UIScrollViewContentInsetAdjustmentNever;
    _buttons = [NSMutableArray array];
    _glass = container(4);
    _row = [UIStackView new];
    _row.spacing = 8;
    _row.alignment = UIStackViewAlignmentCenter;
    _row.translatesAutoresizingMaskIntoConstraints = NO;
    _glass.translatesAutoresizingMaskIntoConstraints = NO;
    [self addSubview:_glass];
    [_glass.contentView addSubview:_row];
    [NSLayoutConstraint activateConstraints:@[
        [_glass.leadingAnchor constraintEqualToAnchor:self.contentLayoutGuide.leadingAnchor],
        [_glass.trailingAnchor constraintEqualToAnchor:self.contentLayoutGuide.trailingAnchor],
        [_glass.topAnchor constraintEqualToAnchor:self.contentLayoutGuide.topAnchor],
        [_glass.bottomAnchor constraintEqualToAnchor:self.contentLayoutGuide.bottomAnchor],
        [_glass.heightAnchor constraintEqualToAnchor:self.frameLayoutGuide.heightAnchor],
        [_row.leadingAnchor constraintEqualToAnchor:_glass.contentView.leadingAnchor],
        [_row.trailingAnchor constraintEqualToAnchor:_glass.contentView.trailingAnchor],
        [_row.topAnchor constraintEqualToAnchor:_glass.contentView.topAnchor],
        [_row.bottomAnchor constraintEqualToAnchor:_glass.contentView.bottomAnchor],
    ]];
    return self;
}

- (BOOL)touchesShouldCancelInContentView:(UIView *)view {
    return YES;
}

- (void)show:(BooSpec *)spec {
    CGFloat side = BooNumber(spec, @"side");
    self.contentInset = UIEdgeInsetsMake(0, side, 0, side);
    NSArray<BooSpec *> *items = BooList(spec, @"items");
    while (_buttons.count > items.count) {
        [_buttons.lastObject removeFromSuperview];
        [_buttons removeLastObject];
    }
    while (_buttons.count < items.count) {
        BooButton *button = [BooButton new];
        [button.widthAnchor constraintLessThanOrEqualToConstant:230].active = YES;
        [button.heightAnchor constraintGreaterThanOrEqualToConstant:36].active = YES;
        [_buttons addObject:button];
        [_row addArrangedSubview:button];
    }
    for (NSUInteger i = 0; i < items.count; i++) [_buttons[i] show:items[i]];
}
@end

/// One capsule of glass with plain buttons in it. The first takes the room.
@implementation BooBar {
    UIVisualEffectView *_glass;
    UIStackView *_row;
    NSMutableArray<BooButton *> *_buttons;
}

- (instancetype)initWithFrame:(CGRect)frame {
    self = [super initWithFrame:frame];
    _buttons = [NSMutableArray array];
    _glass = [UIVisualEffectView new];
    if (@available(iOS 26.0, *)) {
        UIGlassEffect *effect = [UIGlassEffect effectWithStyle:UIGlassEffectStyleRegular];
        effect.interactive = YES;
        _glass.effect = effect;
        _glass.cornerConfiguration = [UICornerConfiguration capsuleConfiguration];
    } else {
        _glass.effect = [UIBlurEffect effectWithStyle:UIBlurEffectStyleSystemMaterial];
        _glass.clipsToBounds = YES;
    }
    _row = [UIStackView new];
    [_glass.contentView addSubview:_row];
    [self addSubview:_glass];
    return self;
}

- (void)layoutSubviews {
    [super layoutSubviews];
    _glass.frame = self.bounds;
    _row.frame = CGRectInset(_glass.bounds, 4, 0);
    if (@available(iOS 26.0, *)) return;
    _glass.layer.cornerRadius = CGRectGetHeight(self.bounds) / 2;
}

- (void)show:(BooSpec *)spec {
    NSArray<BooSpec *> *items = BooList(spec, @"items");
    while (_buttons.count > items.count) {
        [_buttons.lastObject removeFromSuperview];
        [_buttons removeLastObject];
    }
    while (_buttons.count < items.count) {
        BooButton *button = [BooButton new];
        BOOL first = _buttons.count == 0;
        UILayoutPriority hug = first ? UILayoutPriorityDefaultLow : UILayoutPriorityRequired;
        [button setContentHuggingPriority:hug forAxis:UILayoutConstraintAxisHorizontal];
        [button setContentCompressionResistancePriority:hug forAxis:UILayoutConstraintAxisHorizontal];
        [button.widthAnchor constraintGreaterThanOrEqualToConstant:44].active = YES;
        if (first) button.contentHorizontalAlignment = UIControlContentHorizontalAlignmentLeading;
        [_buttons addObject:button];
        [_row addArrangedSubview:button];
    }
    for (NSUInteger i = 0; i < items.count; i++) [_buttons[i] show:items[i]];
}
@end
