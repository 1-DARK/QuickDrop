import AppKit

@objc(QuickDropShare)
final class QuickDropShare: NSViewController {
    private var started = false
    private var urls = [URL]()
    private let status = NSTextField(labelWithString: "Opening QuickDrop…")

    override func loadView() {
        view = NSView(frame: NSRect(x: 0, y: 0, width: 320, height: 96))
        status.frame = NSRect(x: 12, y: 38, width: 296, height: 24)
        status.alignment = .center
        view.addSubview(status)
    }

    override func viewDidAppear() {
        super.viewDidAppear()
        guard !started, let context = extensionContext else { return }
        started = true
        let providers = context.inputItems.compactMap { $0 as? NSExtensionItem }
            .flatMap { $0.attachments ?? [] }
        guard !providers.isEmpty else { return fail(context) }
        load(providers[...], context)
    }

    private func fail(_ context: NSExtensionContext) {
        context.cancelRequest(withError: NSError(domain: "app.quickdrop.notepad.share", code: 1,
            userInfo: [NSLocalizedDescriptionKey: "Could not open the selection. Choose local files or a folder in Finder."]))
    }

    private func load(_ remaining: ArraySlice<NSItemProvider>, _ context: NSExtensionContext) {
        guard let provider = remaining.first else {
            // Target our own containing app, never the default handler for the files.
            let app = Bundle.main.bundleURL.deletingLastPathComponent()
                .deletingLastPathComponent().deletingLastPathComponent()
            NSWorkspace.shared.open(urls, withApplicationAt: app, configuration: .init()) { _, error in
                if let error = error { context.cancelRequest(withError: error) }
                else { context.completeRequest(returningItems: nil) }
            }
            return
        }
        provider.loadItem(forTypeIdentifier: "public.file-url", options: nil) { item, _ in
            let value = (item as? URL) ?? (item as? Data).flatMap { URL(dataRepresentation: $0, relativeTo: nil) }
            DispatchQueue.main.async {
                guard let url = value, url.isFileURL else { return self.fail(context) }
                self.urls.append(url)
                self.load(remaining.dropFirst(), context)
            }
        }
    }
}
