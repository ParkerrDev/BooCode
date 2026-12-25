// The card a message is written on: glass, the system's own text view, and the
// tools under it.
#import "boo.h"

static const CGFloat EDGE = 8, TOOL = 38;
static const int LINES = 7;

@interface BooComposer () <UITextViewDelegate>
@end

@implementation BooComposer {
    UIVisualEffectView *_glass;
    UITextView *_words;
    UILabel *_hint;
    BooButton *_expand;
    UIStackView *_tools;
    UIView *_gap;
    NSMutableArray<BooButton *> *_leading, *_trailing;
    NSString *_key;
    NSInteger _typed, _focus, _max;
    CGFloat _told;
    BOOL _whole;
}

- (instancetype)initWithFrame:(CGRect)frame {
    self = [super initWithFrame:frame];
    _leading = [NSMutableArray array];
    _trailing = [NSMutableArray array];
    _max = NSIntegerMax;
    _focus = -1;
    _glass = [UIVisualEffectView new];
    if (@available(iOS 26.0, *)) {
        _glass.effect = [UIGlassEffect effectWithStyle:UIGlassEffectStyleRegular];
        _glass.cornerConfiguration =
            [UICornerConfiguration configurationWithUniformRadius:[UICornerRadius fixedRadius:26]];
    } else {
        _glass.effect = [UIBlurEffect effectWithStyle:UIBlurEffectStyleSystemMaterial];
        _glass.layer.cornerRadius = 26;
        _glass.layer.cornerCurve = kCACornerCurveContinuous;
        _glass.clipsToBounds = YES;
    }
    [self addSubview:_glass];
    [self addWords];
    _expand = [BooButton new];
    _tools = [UIStackView new];
    _tools.alignment = UIStackViewAlignmentCenter;
    _tools.spacing = 4;
    _gap = [UIView new];
    [_gap setContentHuggingPriority:1 forAxis:UILayoutConstraintAxisHorizontal];
    [_tools addArrangedSubview:_gap];
    for (UIView *view in @[ _words, _hint, _expand, _tools ]) [_glass.contentView addSubview:view];
    [self registerForTraitChanges:@[ UITraitPreferredContentSizeCategory.class ]
                       withAction:@selector(setNeedsLayout)];
    return self;
}

- (void)addWords {
    _words = [UITextView new];
    _words.delegate = self;
    _words.backgroundColor = UIColor.clearColor;
    _words.font = [UIFont preferredFontForTextStyle:UIFontTextStyleBody];
    _words.adjustsFontForContentSizeCategory = YES;
    _words.textContainerInset = UIEdgeInsetsMake(8, 0, 6, 0);
    _hint = [UILabel new];
    _hint.font = _words.font;
    _hint.adjustsFontForContentSizeCategory = YES;
    _hint.textColor = UIColor.placeholderTextColor;
    _hint.isAccessibilityElement = NO;
}

- (CGFloat)fitting:(CGFloat)width {
    CGFloat all = ceil([_words sizeThatFits:CGSizeMake(width, CGFLOAT_MAX)].height);
    CGFloat most = ceil(_words.font.lineHeight * LINES + 14);
    return MIN(MAX(all, 38), most);
}

- (void)layoutSubviews {
    [super layoutSubviews];
    CGRect all = self.bounds;
    if (CGRectGetWidth(all) < 80) return;
    _glass.frame = all;
    if (_whole) {
        _words.frame = all;
        _hint.frame = CGRectMake(5, 8, CGRectGetWidth(all) - 10, ceil(_hint.font.lineHeight));
        return;
    }
    CGFloat wide = CGRectGetWidth(all), side = EDGE + 6, room = wide - side - EDGE - TOOL;
    BOOL back = self.effectiveUserInterfaceLayoutDirection == UIUserInterfaceLayoutDirectionRightToLeft;
    CGFloat tall = [self fitting:room], tools = CGRectGetHeight(all) - EDGE - TOOL;
    _words.frame = CGRectMake(back ? EDGE + TOOL : side, EDGE, room, MAX(tools - EDGE, 38));
    _expand.frame = CGRectMake(back ? EDGE : wide - EDGE - TOOL, EDGE, TOOL, TOOL);
    _hint.frame = CGRectMake(CGRectGetMinX(_words.frame) + 5, EDGE + 8, room - 10, ceil(_hint.font.lineHeight));
    _tools.frame = CGRectMake(EDGE, tools, wide - 2 * EDGE, TOOL);
    CGFloat want = EDGE + tall + 4 + TOOL + EDGE;
    if (fabs(want - _told) > 0.5) {
        _told = want;
        BooSay([@"tall-" stringByAppendingString:_key ?: @""], [NSString stringWithFormat:@"%.0f", want]);
    }
}

- (void)fill:(NSMutableArray<BooButton *> *)now with:(NSArray<BooSpec *> *)items before:(BOOL)before {
    while (now.count > items.count) {
        [now.lastObject removeFromSuperview];
        [now removeLastObject];
    }
    while (now.count < items.count) {
        BooButton *button = [BooButton new];
        [button.heightAnchor constraintEqualToConstant:TOOL].active = YES;
        [button.widthAnchor constraintGreaterThanOrEqualToConstant:TOOL].active = YES;
        NSUInteger at = before ? now.count : _tools.arrangedSubviews.count;
        [now addObject:button];
        [_tools insertArrangedSubview:button atIndex:at];
    }
    for (NSUInteger i = 0; i < items.count; i++) {
        [now[i] show:items[i]];
        BOOL named = BooText(items[i], @"title") != nil;
        UILayoutPriority hold = named ? UILayoutPriorityDefaultLow : UILayoutPriorityRequired;
        [now[i] setContentCompressionResistancePriority:hold forAxis:UILayoutConstraintAxisHorizontal];
        [now[i] setContentHuggingPriority:UILayoutPriorityRequired forAxis:UILayoutConstraintAxisHorizontal];
    }
}

/// A page of its own instead of a card: no glass, no tools, all the room.
- (void)takeWhole:(BOOL)whole {
    if (_whole == whole) return;
    _whole = whole;
    _glass.effect = nil;
    _tools.hidden = YES;
    _words.textContainerInset = UIEdgeInsetsMake(8, 0, 12, 0);
    _words.alwaysBounceVertical = YES;
}

- (void)show:(BooSpec *)spec {
    BooSpec *field = BooPart(spec, @"field");
    _key = BooText(field, @"key");
    [self takeWhole:BooFlag(spec, @"whole")];
    _max = (NSInteger)BooNumber(spec, @"max") ?: NSIntegerMax;
    _hint.text = BooText(field, @"label");
    _words.accessibilityLabel = _hint.text;
    _words.accessibilityIdentifier = BooText(field, @"name");
    BooSpec *expand = BooPart(spec, @"expand");
    if (expand) [_expand show:expand];
    _expand.hidden = !expand;
    [self fill:_leading with:BooList(spec, @"leading") before:YES];
    [self fill:_trailing with:BooList(spec, @"trailing") before:NO];
    // What the app holds may be a few letters behind what was typed since.
    NSString *text = BooText(field, @"text") ?: @"";
    if (_typed == (NSInteger)BooNumber(field, @"seen") && ![_words.text isEqualToString:text]) _words.text = text;
    _hint.hidden = _words.text.length > 0;
    NSInteger focus = (NSInteger)BooNumber(field, @"focus");
    if (_focus != focus) {
        BOOL asked = focus > 0;
        _focus = focus;
        if (asked) BooFocus(_words, 40);
    }
    [self setNeedsLayout];
}

- (BOOL)textView:(UITextView *)view shouldChangeTextInRange:(NSRange)range replacementText:(NSString *)text {
    NSUInteger now = [view.text lengthOfBytesUsingEncoding:NSUTF8StringEncoding];
    NSUInteger more = [text lengthOfBytesUsingEncoding:NSUTF8StringEncoding];
    return more == 0 || now + more <= (NSUInteger)_max;
}

- (void)textViewDidChange:(UITextView *)view {
    _typed += 1;
    _hint.hidden = view.text.length > 0;
    BooSay(_key ?: @"", [NSString stringWithFormat:@"%ld\n%@", (long)_typed, view.text]);
    [self setNeedsLayout];
}
@end
