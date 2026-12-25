// The lifted card of a long press on the page.
#import "boo.h"
#import <objc/runtime.h>

/// Rune gives UIKit the whole page as the thing to lift, and UIKit hides what
/// it lifts, so everything around the card went black. This asks Rune for the
/// menu as before and lifts a picture of the card instead.
@interface BooLift : NSObject <UIContextMenuInteractionDelegate>
@property (nonatomic, weak) id<UIContextMenuInteractionDelegate> page;
@end

@implementation BooLift
- (UIContextMenuConfiguration *)contextMenuInteraction:(UIContextMenuInteraction *)press
                        configurationForMenuAtLocation:(CGPoint)point {
    // A finger that rests on a bar is not for the card under it.
    if ([press.view hitTest:point withEvent:nil] != press.view) return nil;
    return [_page contextMenuInteraction:press configurationForMenuAtLocation:point];
}

- (UITargetedPreview *)contextMenuInteraction:(UIContextMenuInteraction *)press
                                configuration:(UIContextMenuConfiguration *)menu
        highlightPreviewForItemWithIdentifier:(id<NSCopying>)name {
    SEL ask = @selector(contextMenuInteraction:previewForHighlightingMenuWithConfiguration:);
    UIView *view = press.view;
    if (!view.window || ![_page respondsToSelector:ask]) return nil;
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    UIBezierPath *edge = [_page contextMenuInteraction:press
        previewForHighlightingMenuWithConfiguration:menu].parameters.visiblePath;
#pragma clang diagnostic pop
    CGRect card = edge.bounds;
    if (!edge || CGRectIsEmpty(card)) return nil;
    UIView *picture = [view resizableSnapshotViewFromRect:card afterScreenUpdates:NO withCapInsets:UIEdgeInsetsZero];
    if (!picture) return nil;
    UIBezierPath *own = [edge copy];
    [own applyTransform:CGAffineTransformMakeTranslation(-CGRectGetMinX(card), -CGRectGetMinY(card))];
    UIPreviewParameters *look = [UIPreviewParameters new];
    look.backgroundColor = UIColor.clearColor;
    look.visiblePath = own;
    CGPoint middle = CGPointMake(CGRectGetMidX(card), CGRectGetMidY(card));
    UIPreviewTarget *target = [[UIPreviewTarget alloc] initWithContainer:view center:middle];
    return [[UITargetedPreview alloc] initWithView:picture parameters:look target:target];
}
@end

void BooLiftCards(UIView *inside) {
    static char mark;
    Class kind = NSClassFromString(@"RuneView");
    UIView *page = inside;
    for (int i = 0; i < 16 && page && ![page isKindOfClass:kind]; i++) page = page.superview;
    if (!kind || ![page isKindOfClass:kind] || objc_getAssociatedObject(page, &mark)) return;
    for (id<UIInteraction> one in [page.interactions copy]) {
        if (![one isKindOfClass:UIContextMenuInteraction.class]) continue;
        BooLift *lift = [BooLift new];
        lift.page = ((UIContextMenuInteraction *)one).delegate;
        objc_setAssociatedObject(page, &mark, lift, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
        [page removeInteraction:one];
        [page addInteraction:[[UIContextMenuInteraction alloc] initWithDelegate:lift]];
        return;
    }
}
