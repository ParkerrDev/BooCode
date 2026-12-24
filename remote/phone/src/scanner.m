// The camera page that reads a computer's code. Rune has no camera, so this
// small file adds one: the app opens CAMERA below like any link, this page
// answers instead of the system, and the code comes back as a boocode:// link.
#import <AVFoundation/AVFoundation.h>
#import <UIKit/UIKit.h>
#import <objc/runtime.h>

static NSString *const CAMERA = @"camera.boocode.internal";
static NSString *const CLOSED = @"boocode://closed";
static const CGFloat SIDE = 260;

@interface BooScanner : UIViewController <AVCaptureMetadataOutputObjectsDelegate>
@end

@implementation BooScanner {
    AVCaptureSession *_session;
    dispatch_queue_t _queue;
    AVCaptureVideoPreviewLayer *_preview;
    CAShapeLayer *_shade;
    CAShapeLayer *_corners;
    UILabel *_hint;
    UIButton *_settings;
    BOOL _done;
}

+ (void)hand:(NSString *)code {
    UIApplication *app = UIApplication.sharedApplication;
    NSURL *url = [NSURL URLWithString:code];
    if (url && [app.delegate respondsToSelector:@selector(application:openURL:options:)]) {
        [app.delegate application:app openURL:url options:@{}];
    }
}

+ (void)show {
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        if (![scene isKindOfClass:UIWindowScene.class]) continue;
        UIViewController *top = ((UIWindowScene *)scene).keyWindow.rootViewController;
        if (!top) continue;
        for (int i = 0; i < 8 && top.presentedViewController; i++) top = top.presentedViewController;
        if ([top isKindOfClass:BooScanner.class]) return;
        BooScanner *page = [BooScanner new];
        page.modalPresentationStyle = UIModalPresentationOverFullScreen;
        [top presentViewController:page animated:YES completion:nil];
        return;
    }
    [self hand:CLOSED];
}

- (UIStatusBarStyle)preferredStatusBarStyle {
    return UIStatusBarStyleLightContent;
}

- (void)viewDidLoad {
    [super viewDidLoad];
    self.view.backgroundColor = UIColor.blackColor;
    self.modalPresentationCapturesStatusBarAppearance = YES;
    _queue = dispatch_queue_create("dev.parkerr.boocode.scanner", DISPATCH_QUEUE_SERIAL);
    _shade = [CAShapeLayer layer];
    _shade.fillRule = kCAFillRuleEvenOdd;
    _shade.fillColor = [UIColor colorWithWhite:0 alpha:0.5].CGColor;
    [self.view.layer addSublayer:_shade];
    _corners = [CAShapeLayer layer];
    _corners.fillColor = UIColor.clearColor.CGColor;
    _corners.strokeColor = UIColor.whiteColor.CGColor;
    _corners.lineWidth = 4;
    _corners.lineCap = kCALineCapRound;
    [self.view.layer addSublayer:_corners];
    [self addWords];
    [self addClose];
    [self ask];
}

- (void)addWords {
    _hint = [UILabel new];
    _hint.text = @"Scan the code on your computer";
    _hint.textColor = UIColor.whiteColor;
    _hint.font = [UIFont systemFontOfSize:17 weight:UIFontWeightSemibold];
    _hint.textAlignment = NSTextAlignmentCenter;
    _hint.numberOfLines = 0;
    _hint.translatesAutoresizingMaskIntoConstraints = NO;
    [self.view addSubview:_hint];
    UIButtonConfiguration *look = [UIButtonConfiguration filledButtonConfiguration];
    look.title = @"Open Settings";
    look.baseBackgroundColor = UIColor.whiteColor;
    look.baseForegroundColor = UIColor.blackColor;
    look.cornerStyle = UIButtonConfigurationCornerStyleCapsule;
    _settings = [UIButton buttonWithConfiguration:look primaryAction:nil];
    _settings.hidden = YES;
    _settings.translatesAutoresizingMaskIntoConstraints = NO;
    [_settings addTarget:self action:@selector(openSettings) forControlEvents:UIControlEventTouchUpInside];
    [self.view addSubview:_settings];
    [NSLayoutConstraint activateConstraints:@[
        [_hint.centerXAnchor constraintEqualToAnchor:self.view.centerXAnchor],
        [_hint.widthAnchor constraintLessThanOrEqualToConstant:300],
        [_hint.bottomAnchor constraintEqualToAnchor:self.view.centerYAnchor constant:-SIDE / 2 - 34],
        [_settings.centerXAnchor constraintEqualToAnchor:self.view.centerXAnchor],
        [_settings.centerYAnchor constraintEqualToAnchor:self.view.centerYAnchor],
        [_settings.heightAnchor constraintEqualToConstant:50],
    ]];
}

- (void)addClose {
    UIVisualEffect *glass = [UIBlurEffect effectWithStyle:UIBlurEffectStyleSystemThinMaterialDark];
    UIVisualEffectView *round = [[UIVisualEffectView alloc] initWithEffect:glass];
    round.layer.cornerRadius = 22;
    round.clipsToBounds = YES;
    round.translatesAutoresizingMaskIntoConstraints = NO;
    UIButton *close = [UIButton buttonWithType:UIButtonTypeSystem];
    UIImageSymbolConfiguration *size =
        [UIImageSymbolConfiguration configurationWithPointSize:16 weight:UIImageSymbolWeightSemibold];
    [close setImage:[UIImage systemImageNamed:@"xmark" withConfiguration:size] forState:UIControlStateNormal];
    close.tintColor = UIColor.whiteColor;
    close.accessibilityLabel = @"Close";
    close.frame = CGRectMake(0, 0, 44, 44);
    [close addTarget:self action:@selector(cancel) forControlEvents:UIControlEventTouchUpInside];
    [round.contentView addSubview:close];
    [self.view addSubview:round];
    UILayoutGuide *safe = self.view.safeAreaLayoutGuide;
    [NSLayoutConstraint activateConstraints:@[
        [round.leadingAnchor constraintEqualToAnchor:safe.leadingAnchor constant:16],
        [round.topAnchor constraintEqualToAnchor:safe.topAnchor constant:8],
        [round.widthAnchor constraintEqualToConstant:44],
        [round.heightAnchor constraintEqualToConstant:44],
    ]];
}

- (void)viewDidLayoutSubviews {
    [super viewDidLayoutSubviews];
    CGRect all = self.view.bounds;
    CGRect box = CGRectMake(CGRectGetMidX(all) - SIDE / 2, CGRectGetMidY(all) - SIDE / 2, SIDE, SIDE);
    _preview.frame = all;
    UIBezierPath *shade = [UIBezierPath bezierPathWithRect:all];
    [shade appendPath:[UIBezierPath bezierPathWithRoundedRect:box cornerRadius:34]];
    _shade.path = shade.CGPath;
    // Only the four corners of the frame are drawn, all from one shape.
    const CGFloat r = 34, arm = 26;
    UIBezierPath *lines = [UIBezierPath bezierPath];
    for (int i = 0; i < 4; i++) {
        const CGFloat sx = (i == 0 || i == 3) ? 1 : -1, sy = i < 2 ? 1 : -1;
        const CGFloat x = sx > 0 ? CGRectGetMinX(box) : CGRectGetMaxX(box);
        const CGFloat y = sy > 0 ? CGRectGetMinY(box) : CGRectGetMaxY(box);
        [lines moveToPoint:CGPointMake(x, y + sy * (r + arm))];
        [lines addLineToPoint:CGPointMake(x, y + sy * r)];
        [lines addQuadCurveToPoint:CGPointMake(x + sx * r, y) controlPoint:CGPointMake(x, y)];
        [lines addLineToPoint:CGPointMake(x + sx * (r + arm), y)];
    }
    _corners.path = lines.CGPath;
}

- (void)ask {
    AVAuthorizationStatus allowed = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeVideo];
    if (allowed == AVAuthorizationStatusAuthorized) {
        [self begin];
    } else if (allowed == AVAuthorizationStatusNotDetermined) {
        [AVCaptureDevice requestAccessForMediaType:AVMediaTypeVideo completionHandler:^(BOOL ok) {
            dispatch_async(dispatch_get_main_queue(), ^{ ok ? [self begin] : [self refused]; });
        }];
    } else {
        [self refused];
    }
}

- (void)refused {
    [self stand:@"BooCode may not use the camera"];
    _settings.hidden = NO;
}

- (void)stand:(NSString *)words {
    _hint.text = words;
    _corners.hidden = YES;
    _shade.hidden = YES;
}

- (void)begin {
    AVCaptureDevice *camera = [AVCaptureDevice defaultDeviceWithMediaType:AVMediaTypeVideo];
    AVCaptureDeviceInput *input = camera ? [AVCaptureDeviceInput deviceInputWithDevice:camera error:nil] : nil;
    AVCaptureMetadataOutput *output = [AVCaptureMetadataOutput new];
    _session = [AVCaptureSession new];
    if (!input || ![_session canAddInput:input] || ![_session canAddOutput:output]) {
        [self stand:@"No camera here. Paste the code instead."];
        return;
    }
    [_session addInput:input];
    [_session addOutput:output];
    if (![output.availableMetadataObjectTypes containsObject:AVMetadataObjectTypeQRCode]) {
        [self stand:@"This camera cannot read codes. Paste the code instead."];
        return;
    }
    output.metadataObjectTypes = @[ AVMetadataObjectTypeQRCode ];
    [output setMetadataObjectsDelegate:self queue:dispatch_get_main_queue()];
    _preview = [AVCaptureVideoPreviewLayer layerWithSession:_session];
    _preview.videoGravity = AVLayerVideoGravityResizeAspectFill;
    _preview.frame = self.view.bounds;
    [self.view.layer insertSublayer:_preview atIndex:0];
    AVCaptureSession *session = _session;
    dispatch_async(_queue, ^{ [session startRunning]; });
}

- (void)captureOutput:(AVCaptureOutput *)output
    didOutputMetadataObjects:(NSArray<__kindof AVMetadataObject *> *)found
              fromConnection:(AVCaptureConnection *)connection {
    for (AVMetadataObject *one in found) {
        if (_done || ![one isKindOfClass:AVMetadataMachineReadableCodeObject.class]) continue;
        NSString *code = ((AVMetadataMachineReadableCodeObject *)one).stringValue;
        if (![code containsString:@"://pair#"] || code.length > 2048) {
            _hint.text = @"That is not a BooCode code";
            continue;
        }
        [[UINotificationFeedbackGenerator new] notificationOccurred:UINotificationFeedbackTypeSuccess];
        [self leave:code];
    }
}

- (void)leave:(NSString *)code {
    if (_done) return;
    _done = YES;
    AVCaptureSession *session = _session;
    dispatch_async(_queue, ^{ [session stopRunning]; });
    [self dismissViewControllerAnimated:YES completion:nil];
    [BooScanner hand:code];
}

- (void)cancel {
    [self leave:CLOSED];
}

- (BOOL)accessibilityPerformEscape {
    [self cancel];
    return YES;
}

- (void)openSettings {
    NSURL *url = [NSURL URLWithString:UIApplicationOpenSettingsURLString];
    [UIApplication.sharedApplication openURL:url options:@{} completionHandler:nil];
    [self cancel];
}
@end

@interface UIApplication (BooScanner)
@end

@implementation UIApplication (BooScanner)
+ (void)load {
    Method system = class_getInstanceMethod(self, @selector(openURL:options:completionHandler:));
    Method ours = class_getInstanceMethod(self, @selector(boo_openURL:options:completionHandler:));
    if (system && ours) method_exchangeImplementations(system, ours);
}

- (void)boo_openURL:(NSURL *)url
              options:(NSDictionary<UIApplicationOpenExternalURLOptionsKey, id> *)options
    completionHandler:(void (^)(BOOL))done {
    if ([url.host isEqualToString:CAMERA]) {
        [BooScanner show];
        if (done) done(YES);
        return;
    }
    // The two were exchanged, so this is the system's own.
    [self boo_openURL:url options:options completionHandler:done];
}
@end
