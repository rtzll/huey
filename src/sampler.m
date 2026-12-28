#import <AppKit/AppKit.h>

// Accessed on the AppKit thread. NSColorSampler owns the loupe and cancellation.
// Never sample our combined desktop image or keep a screen recording running.
typedef struct { float x, y; int32_t rgb; } Pick;
static NSColorSampler *sampler;
static Pick result;
static NSStatusItem *item;

static NSRect primaryScreenFrame(void) {
    NSScreen *screen = NSScreen.screens.firstObject;
    return screen ? screen.frame : NSZeroRect;
}

static int clampByte(CGFloat component) {
    if (component <= 0.0) return 0;
    if (component >= 1.0) return 255;
    return (int)lround(component * 255.0);
}

static Pick pointer(int32_t rgb) {
    NSPoint p = NSEvent.mouseLocation;
    NSRect screen = primaryScreenFrame();
    return (Pick){p.x - NSMinX(screen), NSMaxY(screen) - p.y, rgb};
}
Pick huey_pointer(float *width, float *height) {
    NSRect screen = primaryScreenFrame();
    *width = NSWidth(screen);
    *height = NSHeight(screen);
    return pointer(-2);
}

Pick huey_cursor(float *width) {
    if (sampler) return pointer(-2);
    *width = NSWidth(primaryScreenFrame());
    return result;
}

void huey_begin(void) {
    if (sampler) return;
    sampler = [NSColorSampler new];
    // Let the click that woke Huey finish before entering the system picker.
    dispatch_async(dispatch_get_main_queue(), ^{
        [sampler showSamplerWithSelectionHandler:^(NSColor *color) {
            NSColor *s = [color colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
            int rgb = -1;
            if (s) {
                rgb = clampByte(s.redComponent) << 16 |
                      clampByte(s.greenComponent) << 8 |
                      clampByte(s.blueComponent);
            }
            result = pointer(rgb);
            sampler = nil;
        }];
    });
}

extern void huey_pick(void);

@interface HueyCommands : NSObject
@end
@implementation HueyCommands
- (void)pick:(id)sender { huey_pick(); }
@end
static HueyCommands *commands;

void huey_menu(bool shortcut, const uint8_t *bytes, size_t count) {
    commands = [HueyCommands new];
    item = [NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
    item.button.accessibilityLabel = @"Huey";
    item.button.toolTip = @"Huey";
    NSImage *image = [[NSImage alloc] initWithData:[NSData dataWithBytes:bytes length:count]];
    if (image.valid) {
        image.template = YES;
        item.button.image = image;
    } else {
        item.button.title = @"Huey";
    }

    NSMenu *menu = [[NSMenu alloc] initWithTitle:@"Huey"];
    NSMenuItem *pick = [menu addItemWithTitle:@"Pick a Color" action:@selector(pick:)
                               keyEquivalent:shortcut ? @"h" : @""];
    pick.keyEquivalentModifierMask = NSEventModifierFlagControl | NSEventModifierFlagShift;
    pick.target = commands;
    [menu addItem:NSMenuItem.separatorItem];
    NSMenuItem *quit = [menu addItemWithTitle:@"Quit Huey" action:@selector(terminate:) keyEquivalent:@"q"];
    quit.target = NSApp;
    item.menu = menu;
}
