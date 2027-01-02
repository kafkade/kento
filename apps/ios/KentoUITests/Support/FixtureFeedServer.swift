import Foundation
import Network

/// A small HTTP/1.1 server on localhost for the feed UI checks (spec 002,
/// contracts/feeds-ui.md "UI checks"). It runs in the UI test's own process,
/// on the loopback interface only, and serves the Rust tests' feed fixtures
/// (`crates/kento-uniffi/tests/fixtures/feeds`, copied into the test bundle as
/// `feeds/`) or any response a test sets. A test types ``url(_:)`` into the
/// subscribe form; the app fetches it through the Rust core.
///
/// Each response closes its connection. A path's response can be swapped
/// between requests, for example to make a feed fail or gain an entry.
final class FixtureFeedServer: @unchecked Sendable {
    struct Response {
        var status: Int = 200
        var contentType: String
        var body: Data
    }

    /// The port the server listens on.
    var port: UInt16 { listener.port?.rawValue ?? 0 }

    private let listener: NWListener
    private let queue = DispatchQueue(label: "kento.fixture-feed-server")
    private let lock = NSLock()
    private var routes: [String: Response] = [:]
    private var log: [String] = []

    init() throws {
        let parameters = NWParameters.tcp
        parameters.requiredInterfaceType = .loopback
        parameters.allowLocalEndpointReuse = true
        listener = try NWListener(using: parameters, on: .any)

        let ready = DispatchSemaphore(value: 0)
        let failure = Locked<NWError?>(nil)
        listener.stateUpdateHandler = { state in
            switch state {
            case .ready:
                ready.signal()
            case let .failed(error):
                failure.value = error
                ready.signal()
            default:
                break
            }
        }
        listener.newConnectionHandler = { [weak self] connection in
            self?.accept(connection)
        }
        listener.start(queue: queue)
        guard ready.wait(timeout: .now() + 10) == .success else {
            throw NSError(domain: "FixtureFeedServer", code: 1, userInfo: [
                NSLocalizedDescriptionKey: "the fixture server didn't start",
            ])
        }
        if let error = failure.value { throw error }
    }

    deinit {
        listener.cancel()
    }

    func stop() {
        listener.cancel()
    }

    /// The address a test types: `http://localhost:<port><path>`.
    func url(_ path: String) -> String {
        "http://localhost:\(port)\(path)"
    }

    /// Serves `response` at `path` from now on.
    func set(_ path: String, _ response: Response) {
        lock.withLock { routes[path] = response }
    }

    /// Serves the fixture file `name` (in the bundle's `feeds/`) at `path`.
    func serveFixture(_ name: String, at path: String) throws {
        set(path, Response(contentType: Self.contentType(for: name), body: try Self.fixture(name)))
    }

    /// Serves `body` at `path` as `contentType`.
    func serve(_ body: String, at path: String, contentType: String) {
        set(path, Response(contentType: contentType, body: Data(body.utf8)))
    }

    /// Makes `path` answer with `status` and a short text body.
    func fail(_ path: String, status: Int) {
        set(path, Response(status: status, contentType: "text/plain", body: Data("error \(status)".utf8)))
    }

    /// The paths requested so far, in order.
    var requestedPaths: [String] {
        lock.withLock { log }
    }

    /// A fixture file's bytes.
    static func fixture(_ name: String) throws -> Data {
        let bundle = Bundle(for: FixtureFeedServer.self)
        guard let url = bundle.url(forResource: name, withExtension: nil, subdirectory: "feeds") else {
            throw NSError(domain: "FixtureFeedServer", code: 3, userInfo: [
                NSLocalizedDescriptionKey: "no fixture feeds/\(name) in the test bundle",
            ])
        }
        return try Data(contentsOf: url)
    }

    private static func contentType(for name: String) -> String {
        switch (name as NSString).pathExtension {
        case "xml": "application/xml; charset=utf-8"
        case "json": "application/feed+json; charset=utf-8"
        case "html": "text/html; charset=utf-8"
        default: "text/plain; charset=utf-8"
        }
    }

    // MARK: - HTTP

    private func accept(_ connection: NWConnection) {
        connection.start(queue: queue)
        receive(on: connection, buffer: Data())
    }

    private func receive(on connection: NWConnection, buffer: Data) {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 64 * 1024) { [weak self] data, _, done, error in
            guard let self else { return connection.cancel() }
            var buffer = buffer
            if let data { buffer.append(data) }
            if let end = buffer.range(of: Data("\r\n\r\n".utf8)) {
                let head = String(decoding: buffer[..<end.lowerBound], as: UTF8.self)
                self.respond(on: connection, head: head)
            } else if done || error != nil || buffer.count > 64 * 1024 {
                connection.cancel()
            } else {
                self.receive(on: connection, buffer: buffer)
            }
        }
    }

    private func respond(on connection: NWConnection, head: String) {
        let requestLine = head.components(separatedBy: "\r\n").first ?? ""
        let parts = requestLine.split(separator: " ")
        let target = parts.count > 1 ? String(parts[1]) : "/"
        let path = String(target.split(separator: "?", maxSplits: 1).first ?? "/")
        let response = lock.withLock { () -> Response? in
            log.append(path)
            return routes[path]
        } ?? Response(status: 404, contentType: "text/plain", body: Data("not found".utf8))

        var header = "HTTP/1.1 \(response.status) \(Self.reason(response.status))\r\n"
        header += "Content-Type: \(response.contentType)\r\n"
        header += "Content-Length: \(response.body.count)\r\n"
        header += "Connection: close\r\n\r\n"
        var bytes = Data(header.utf8)
        bytes.append(response.body)
        connection.send(content: bytes, completion: .contentProcessed { _ in
            connection.cancel()
        })
    }

    private static func reason(_ status: Int) -> String {
        switch status {
        case 200: "OK"
        case 404: "Not Found"
        case 410: "Gone"
        case 500: "Internal Server Error"
        default: "Status"
        }
    }
}

/// A value shared with the listener's queue.
private final class Locked<Value>: @unchecked Sendable {
    private let lock = NSLock()
    private var stored: Value

    init(_ value: Value) { stored = value }

    var value: Value {
        get { lock.withLock { stored } }
        set { lock.withLock { stored = newValue } }
    }
}
