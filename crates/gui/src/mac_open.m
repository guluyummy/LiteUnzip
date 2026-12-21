#import <AppKit/AppKit.h>

extern void zip_gui_open(const char *path);

@interface ArchiveOpenHandler : NSObject
@end

@implementation ArchiveOpenHandler
- (void)install:(NSNotification *)notification {
    // Keep winit's application delegate. AppKit sends the initial 'odoc'
    // after willFinishLaunching and before the first egui frame.
    [NSAppleEventManager.sharedAppleEventManager
        setEventHandler:self andSelector:@selector(openDocuments:reply:)
        forEventClass:kCoreEventClass andEventID:kAEOpenDocuments];
}

- (void)openDocuments:(NSAppleEventDescriptor *)event
                reply:(NSAppleEventDescriptor *)reply {
    NSAppleEventDescriptor *items = [event paramDescriptorForKeyword:keyDirectObject];
    for (NSInteger i = 1; i <= items.numberOfItems; ++i) {
        NSURL *url = [[items descriptorAtIndex:i] coerceToDescriptorType:typeFileURL].fileURLValue;
        if (!url.isFileURL || !url.fileSystemRepresentation) continue;
        zip_gui_open(url.fileSystemRepresentation);
        [NSApp unhide:nil];
        [NSApp activateIgnoringOtherApps:YES];
        for (NSWindow *window in NSApp.windows) {
            if (!window.canBecomeMainWindow) continue;
            if (window.miniaturized) [window deminiaturize:nil];
            [window makeKeyAndOrderFront:nil];
            break;
        }
        break; // Single preview, same selection policy as window drops.
    }
}
@end

void zip_gui_listen(void) {
    static ArchiveOpenHandler *handler;
    handler = [ArchiveOpenHandler new];
    [NSNotificationCenter.defaultCenter addObserver:handler selector:@selector(install:)
        name:NSApplicationWillFinishLaunchingNotification object:nil];
}
