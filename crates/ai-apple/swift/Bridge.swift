import Foundation
@_weakLinked import FoundationModels

public typealias ReplyCallback = @convention(c) (UnsafeMutableRawPointer?, Int32, UnsafePointer<CChar>?) -> Void

private enum Status {
    static let success: Int32 = 0
    static let refused: Int32 = 10
    static let notReady: Int32 = 11
    static let transport: Int32 = 12
    static let malformed: Int32 = 13
    static let cancelled: Int32 = 14
    static let osTooOld: Int32 = 15
}

private struct Reply: @unchecked Sendable {
    let callback: ReplyCallback
    let context: UnsafeMutableRawPointer?

    func send(_ status: Int32, _ text: String? = nil) {
        if let text {
            text.withCString { callback(context, status, $0) }
        } else {
            callback(context, status, nil)
        }
    }
}

private final class Job: @unchecked Sendable {
    var task: Task<Void, Never>?
}

@available(macOS 26.0, *)
private func generate(instructions: String, input: String, schemaJSON: String) async -> (Int32, String?) {
    do {
        let schema = try JSONDecoder().decode(GenerationSchema.self, from: Data(schemaJSON.utf8))
        let session = LanguageModelSession(model: SystemLanguageModel.default, instructions: instructions)
        let response = try await session.respond(
            to: input,
            schema: schema,
            options: GenerationOptions(temperature: 0)
        )
        return (Status.success, response.content.jsonString)
    } catch is CancellationError {
        return (Status.cancelled, nil)
    } catch is DecodingError {
        return (Status.malformed, nil)
    } catch let error as LanguageModelSession.GenerationError {
        switch error {
        case .assetsUnavailable:
            return (Status.notReady, nil)
        case .decodingFailure:
            return (Status.malformed, nil)
        case .rateLimited, .concurrentRequests:
            return (Status.transport, nil)
        default:
            return (Status.refused, nil)
        }
    } catch {
        return (Status.transport, nil)
    }
}

@_cdecl("hk_ai_availability")
public func hkAiAvailability() -> Int32 {
    guard #available(macOS 26.0, *) else { return 4 }
    switch SystemLanguageModel.default.availability {
    case .available:
        return 0
    case .unavailable(.deviceNotEligible):
        return 1
    case .unavailable(.appleIntelligenceNotEnabled):
        return 2
    case .unavailable(.modelNotReady):
        return 3
    case .unavailable:
        return 3
    }
}

@_cdecl("hk_ai_prewarm")
public func hkAiPrewarm() {
    guard #available(macOS 26.0, *) else { return }
    LanguageModelSession(model: SystemLanguageModel.default).prewarm()
}

@_cdecl("hk_ai_generate")
public func hkAiGenerate(
    _ instructions: UnsafePointer<CChar>,
    _ input: UnsafePointer<CChar>,
    _ schema: UnsafePointer<CChar>,
    _ callback: ReplyCallback,
    _ context: UnsafeMutableRawPointer?
) -> UnsafeMutableRawPointer {
    let reply = Reply(callback: callback, context: context)
    let job = Job()
    let handle = Unmanaged.passRetained(job).toOpaque()
    guard #available(macOS 26.0, *) else {
        reply.send(Status.osTooOld)
        return handle
    }
    let instructionsText = String(cString: instructions)
    let inputText = String(cString: input)
    let schemaText = String(cString: schema)
    job.task = Task {
        let (status, text) = await generate(
            instructions: instructionsText,
            input: inputText,
            schemaJSON: schemaText
        )
        reply.send(status, text)
    }
    return handle
}

@_cdecl("hk_ai_cancel")
public func hkAiCancel(_ handle: UnsafeMutableRawPointer) {
    Unmanaged<Job>.fromOpaque(handle).takeUnretainedValue().task?.cancel()
}

@_cdecl("hk_ai_release")
public func hkAiRelease(_ handle: UnsafeMutableRawPointer) {
    Unmanaged<Job>.fromOpaque(handle).release()
}
