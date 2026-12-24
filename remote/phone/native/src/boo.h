// The parts of the native controls that the files here share.
#import <UIKit/UIKit.h>

typedef NSDictionary<NSString *, id> BooSpec;

/// A control that can be described again at any time.
@protocol BooControl <NSObject>
- (void)show:(BooSpec *)spec;
@end

/// Tell the app what the person did. Safe from any UIKit callback.
void BooSay(NSString *key, NSString *value);

/// The words under this name, or nil for none.
NSString *BooText(BooSpec *spec, NSString *key);
double BooNumber(BooSpec *spec, NSString *key);
BOOL BooFlag(BooSpec *spec, NSString *key);
NSArray<BooSpec *> *BooList(BooSpec *spec, NSString *key);
/// A description inside another, or nil.
BooSpec *BooPart(BooSpec *spec, NSString *key);
/// A colour written as "rrggbb", or nil.
UIColor *BooColor(BooSpec *spec, NSString *key);
UIImage *BooSymbol(BooSpec *spec);

/// A menu from sections of items. Items may hold sections of their own.
UIMenu *BooMenu(NSArray<BooSpec *> *sections);
void BooDress(UIButton *button, BooSpec *item);
/// The controller a view belongs to.
UIViewController *BooOwner(UIView *view);
/// Give this field the keyboard, as soon as its page is there to take it.
void BooFocus(UIView *field, int tries);
/// Make long presses on the page around this view lift only the pressed card.
void BooLiftCards(UIView *inside);

@interface BooButton : UIButton <BooControl>
@end
@interface BooNav : UIView <BooControl>
@end
@interface BooTabs : UIView <BooControl>
@end
@interface BooSegments : UISegmentedControl <BooControl>
@end
/// The system's search field. It says its text as it changes.
@interface BooFind : UISearchBar <BooControl>
@end
@interface BooPills : UIScrollView <BooControl>
@end
@interface BooBar : UIView <BooControl>
@end
@interface BooComposer : UIView <BooControl>
@end
@interface BooTable : UITableView <BooControl>
@end
