// A grouped list as the system draws it, in a page or in a sheet.
#import "boo.h"

/// A cell with a text field, for adding a line.
@interface BooFieldCell : UITableViewCell <UITextFieldDelegate>
@property (nonatomic, readonly) UITextField *field;
@property (nonatomic) NSString *key;
@end

@implementation BooFieldCell
- (instancetype)initWithStyle:(UITableViewCellStyle)style reuseIdentifier:(NSString *)name {
    self = [super initWithStyle:style reuseIdentifier:name];
    self.selectionStyle = UITableViewCellSelectionStyleNone;
    _field = [UITextField new];
    _field.font = [UIFont preferredFontForTextStyle:UIFontTextStyleBody];
    _field.adjustsFontForContentSizeCategory = YES;
    _field.returnKeyType = UIReturnKeyDone;
    _field.delegate = self;
    _field.translatesAutoresizingMaskIntoConstraints = NO;
    [self.contentView addSubview:_field];
    UILayoutGuide *room = self.contentView.layoutMarginsGuide;
    [NSLayoutConstraint activateConstraints:@[
        [_field.leadingAnchor constraintEqualToAnchor:room.leadingAnchor],
        [_field.trailingAnchor constraintEqualToAnchor:room.trailingAnchor],
        [_field.topAnchor constraintEqualToAnchor:self.contentView.topAnchor],
        [_field.bottomAnchor constraintEqualToAnchor:self.contentView.bottomAnchor],
        [_field.heightAnchor constraintGreaterThanOrEqualToConstant:48],
    ]];
    return self;
}

- (BOOL)textFieldShouldReturn:(UITextField *)field {
    if (field.text.length) BooSay(_key ?: @"", field.text);
    else [field resignFirstResponder];
    field.text = @"";
    return NO;
}
@end

/// A cell that is one control, as wide as the cell.
@interface BooChoiceCell : UITableViewCell
@property (nonatomic, readonly) BooSegments *segments;
@end

@implementation BooChoiceCell
- (instancetype)initWithStyle:(UITableViewCellStyle)style reuseIdentifier:(NSString *)name {
    self = [super initWithStyle:style reuseIdentifier:name];
    self.selectionStyle = UITableViewCellSelectionStyleNone;
    _segments = [BooSegments new];
    _segments.translatesAutoresizingMaskIntoConstraints = NO;
    [self.contentView addSubview:_segments];
    [NSLayoutConstraint activateConstraints:@[
        [_segments.leadingAnchor constraintEqualToAnchor:self.contentView.leadingAnchor constant:12],
        [_segments.trailingAnchor constraintEqualToAnchor:self.contentView.trailingAnchor constant:-12],
        [_segments.topAnchor constraintEqualToAnchor:self.contentView.topAnchor constant:10],
        [_segments.bottomAnchor constraintEqualToAnchor:self.contentView.bottomAnchor constant:-10],
    ]];
    return self;
}
@end

@interface BooRows : UITableViewDiffableDataSource <NSNumber *, NSString *>
@property (nonatomic) NSArray<BooSpec *> *sections;
@end

@implementation BooRows
- (NSString *)tableView:(UITableView *)table titleForHeaderInSection:(NSInteger)at {
    return (NSUInteger)at < _sections.count ? BooText(_sections[(NSUInteger)at], @"title") : nil;
}
- (NSString *)tableView:(UITableView *)table titleForFooterInSection:(NSInteger)at {
    return (NSUInteger)at < _sections.count ? BooText(_sections[(NSUInteger)at], @"note") : nil;
}
- (BOOL)tableView:(UITableView *)table canEditRowAtIndexPath:(NSIndexPath *)path {
    return YES;
}
@end

@interface BooTable () <UITableViewDelegate>
@end

@implementation BooTable {
    BooRows *_rows;
    NSDictionary<NSString *, BooSpec *> *_known;
    NSArray<BooSpec *> *_shown;
}

- (instancetype)initWithFrame:(CGRect)frame {
    self = [super initWithFrame:frame style:UITableViewStyleInsetGrouped];
    self.delegate = self;
    self.keyboardDismissMode = UIScrollViewKeyboardDismissModeInteractive;
    [self registerClass:UITableViewCell.class forCellReuseIdentifier:@"row"];
    [self registerClass:BooFieldCell.class forCellReuseIdentifier:@"field"];
    [self registerClass:BooChoiceCell.class forCellReuseIdentifier:@"choice"];
    __weak BooTable *weak = self;
    _rows = [[BooRows alloc] initWithTableView:self
                                  cellProvider:^UITableViewCell *(UITableView *table, NSIndexPath *path, NSString *key) {
        return [weak cell:key at:path];
    }];
    return self;
}

- (UITableViewCell *)cell:(NSString *)key at:(NSIndexPath *)path {
    BooSpec *spec = _known[key];
    if (BooList(spec, @"items").count) {
        BooChoiceCell *cell = [self dequeueReusableCellWithIdentifier:@"choice" forIndexPath:path];
        [cell.segments show:spec];
        return cell;
    }
    if (BooFlag(spec, @"input")) {
        BooFieldCell *cell = [self dequeueReusableCellWithIdentifier:@"field" forIndexPath:path];
        cell.key = key;
        cell.field.placeholder = BooText(spec, @"label");
        cell.field.accessibilityIdentifier = key;
        return cell;
    }
    UITableViewCell *cell = [self dequeueReusableCellWithIdentifier:@"row" forIndexPath:path];
    UIListContentConfiguration *look = UIListContentConfiguration.valueCellConfiguration;
    look.text = BooText(spec, @"label");
    look.secondaryText = BooText(spec, @"detail");
    look.image = BooSymbol(spec);
    UIColor *ink = BooFlag(spec, @"danger") ? UIColor.systemRedColor
        : BooFlag(spec, @"link") ? self.tintColor : UIColor.labelColor;
    look.textProperties.color = BooFlag(spec, @"faint") ? UIColor.secondaryLabelColor : ink;
    look.imageProperties.tintColor = BooColor(spec, @"ink") ?: ink;
    cell.contentConfiguration = look;
    BOOL still = BooFlag(spec, @"still");
    cell.selectionStyle = still ? UITableViewCellSelectionStyleNone : UITableViewCellSelectionStyleDefault;
    cell.accessoryType = BooFlag(spec, @"ticked") ? UITableViewCellAccessoryCheckmark
        : BooFlag(spec, @"more") ? UITableViewCellAccessoryDisclosureIndicator : UITableViewCellAccessoryNone;
    UIActivityIndicatorView *turning = nil;
    if (BooFlag(spec, @"busy")) {
        turning = [[UIActivityIndicatorView alloc] initWithActivityIndicatorStyle:UIActivityIndicatorViewStyleMedium];
        [turning startAnimating];
    }
    cell.accessoryView = turning;
    cell.accessibilityIdentifier = key;
    cell.accessibilityTraits = still ? UIAccessibilityTraitStaticText : UIAccessibilityTraitButton;
    if (BooFlag(spec, @"ticked")) cell.accessibilityTraits |= UIAccessibilityTraitSelected;
    return cell;
}

- (void)show:(BooSpec *)spec {
    UIEdgeInsets room = UIEdgeInsetsMake(BooNumber(spec, @"head"), 0, BooNumber(spec, @"foot"), 0);
    if (!UIEdgeInsetsEqualToEdgeInsets(room, self.contentInset)) {
        // On a page the bars are the app's own, and it knows their size.
        self.contentInsetAdjustmentBehavior = UIScrollViewContentInsetAdjustmentNever;
        CGFloat from = self.contentOffset.y + self.contentInset.top;
        self.contentInset = room;
        self.verticalScrollIndicatorInsets = room;
        self.contentOffset = CGPointMake(0, from - room.top);
    }
    NSArray<BooSpec *> *sections = BooList(spec, @"sections");
    if ([sections isEqualToArray:_shown]) return;
    NSMutableDictionary *known = [NSMutableDictionary dictionary];
    NSMutableArray *changed = [NSMutableArray array];
    NSDiffableDataSourceSnapshot<NSNumber *, NSString *> *next = [NSDiffableDataSourceSnapshot new];
    for (NSUInteger i = 0; i < sections.count; i++) {
        [next appendSectionsWithIdentifiers:@[ @(i) ]];
        NSMutableArray *keys = [NSMutableArray array];
        for (BooSpec *row in BooList(sections[i], @"items")) {
            NSString *key = BooText(row, @"key");
            if (!key || known[key]) continue;
            known[key] = row;
            [keys addObject:key];
            if (_known[key] && ![_known[key] isEqualToDictionary:row]) [changed addObject:key];
        }
        [next appendItemsWithIdentifiers:keys];
    }
    [next reconfigureItemsWithIdentifiers:changed];
    BOOL first = _shown == nil;
    _known = known;
    _shown = sections;
    _rows.sections = sections;
    [_rows applySnapshot:next animatingDifferences:!first && self.window != nil];
}

- (BOOL)tableView:(UITableView *)table shouldHighlightRowAtIndexPath:(NSIndexPath *)path {
    BooSpec *spec = _known[[_rows itemIdentifierForIndexPath:path] ?: @""];
    return spec && !BooFlag(spec, @"still") && !BooFlag(spec, @"input") && !BooList(spec, @"items").count;
}

- (void)tableView:(UITableView *)table didSelectRowAtIndexPath:(NSIndexPath *)path {
    [table deselectRowAtIndexPath:path animated:YES];
    NSString *key = [_rows itemIdentifierForIndexPath:path];
    if (key) BooSay(key, @"");
}

- (UISwipeActionsConfiguration *)tableView:(UITableView *)table
    trailingSwipeActionsConfigurationForRowAtIndexPath:(NSIndexPath *)path {
    BooSpec *swipe = _known[[_rows itemIdentifierForIndexPath:path] ?: @""][@"swipe"];
    if (![swipe isKindOfClass:NSDictionary.class]) return [UISwipeActionsConfiguration configurationWithActions:@[]];
    NSString *key = BooText(swipe, @"key") ?: @"";
    UIContextualAction *act = [UIContextualAction
        contextualActionWithStyle:UIContextualActionStyleDestructive
                            title:BooText(swipe, @"label")
                          handler:^(UIContextualAction *one, UIView *from, void (^done)(BOOL)) {
        BooSay(key, @"");
        done(YES);
    }];
    return [UISwipeActionsConfiguration configurationWithActions:@[ act ]];
}
@end
