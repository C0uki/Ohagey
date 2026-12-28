// Engine settings and on-disk locations (decisions 0008 / 0010 / 0014 / 0024 / 0025).
//
// Settings are written by the WinUI 3 settings app into HKCU, and the engine
// reads them and watches the key for changes rather than receiving push
// notifications over IPC (decision 0014). The value names and how raw values
// become settings are in SettingsSchema.swift; reading the registry is
// RegistrySettings.swift in the executable target.

import Foundation

/// Inference backend for Zenzai (decision 0010).
///
/// `Sendable` because it travels inside `EngineResponse.ping`, which crosses
/// isolation boundaries: conversion runs on the main actor while connections
/// are served off it.
public enum Backend: String, Sendable {
    case cpu
    case cuda
    case vulkan
}

/// Everything the engine needs to build `ConvertRequestOptions`.
///
/// `Sendable` for the same reason as `Backend`: settings are read on one actor
/// and applied on another when a hot-reload lands (decision 0014).
public struct EngineSettings: Sendable, Equatable {
    /// Learning is on by default; the settings app can disable and erase it
    /// for shared machines such as school PCs (decision 0025).
    public var learningEnabled: Bool = true
    /// Whether what the user commits also re-ranks Zenzai's own output
    /// (decision 0034).
    ///
    /// Separate from `learningEnabled` because it is a different bargain: the
    /// converter's learning store is an opaque database, while this keeps a
    /// plain-text corpus of committed phrases on disk in order to retrain from
    /// it. Switching learning off switches this off too — never the reverse.
    ///
    /// ── On by default, since the base model ships (decision 0034) ─────────
    ///
    /// It was off for a month, and the reason was measured: confirming one
    /// phrase cost 15 to 18 of 30 otherwise-correct conversions. That turned
    /// out to be a consequence of *how the personal model was built*, not of
    /// the feature. Trained from nothing it assigns the smoothing floor to
    /// every word the user has not typed, and subtracting the base then
    /// penalises the whole rest of the language. Trained by resuming from the
    /// base it is the same model with the user's counts added, the difference
    /// outside their own text is 0.00 logits, and the evaluation set comes
    /// through untouched — 30 of 30 — while the confirmed candidate still
    /// climbs to the top.
    ///
    /// Resuming needs a base model with all five files, which the published
    /// one does not have. Ohagey now trains and ships its own, so the
    /// condition holds on an ordinary installation.
    ///
    /// `personalizationMode` refuses to apply anything when the base cannot
    /// be resumed from, so this being on cannot reintroduce the damage on a
    /// machine where the download failed: the feature does nothing there
    /// rather than doing harm.
    ///
    /// ── What being on costs the user ──────────────────────────────────────
    ///
    /// A plain-text file of the phrases they confirmed, kept so the model can
    /// be retrained from it. The converter's own learning store records the
    /// same thing, but opaquely; this one can be read in Notepad. It lives
    /// under `%LOCALAPPDATA%`, the settings app erases it, and switching
    /// either switch off deletes it (decision 0025).
    ///
    /// Retraining also costs about a second and 48 MB of peak memory per
    /// megabyte of base — the reason the shipped base is 9.4 MB rather than
    /// the 42.6 MB of the published one, and the reason runs are rate-limited
    /// to a tenth of the machine (`PersonalizationLayout.trainingDutyCycle`).
    public var personalizationEnabled: Bool = true
    /// How hard the personal model is allowed to push Zenzai's ranking.
    ///
    /// azooKey-Desktop, which ships the same converter and the same base
    /// language model, offers 0.5 / 1.0 / 1.5 and defaults to 1.0. Ohagey
    /// follows it.
    ///
    /// An earlier default of 0.15 was reasoned out rather than measured: with
    /// no base model the mixing term does not cancel, so a smaller alpha
    /// looked safer. Measuring it once Zenzai was genuinely running showed the
    /// opposite — 0.15 moved an ordinary correction not at all, while a
    /// heavily repeated one wrecked the whole candidate list. The problem was
    /// the missing base, not the size of alpha. See decision 0034.
    public var personalizationAlpha: Double = 1.0
    public var backend: Backend = .cpu
    /// Upper bound on Zenzai inference steps per request. Surfaced here so the
    /// latency/quality tradeoff is tunable without a rebuild.
    public var zenzaiInferenceLimit: Int = 10
    /// Idle seconds before the server exits when no client is connected
    /// (decision 0015). Zero keeps it resident.
    ///
    /// ── Why the default is zero ────────────────────────────────────────────
    ///
    /// Decision 0015 chose on-demand launch with an idle exit so an IME nobody
    /// is using costs nothing. That works only for clients that can start the
    /// engine, and **an AppContainer application cannot**: `CreateProcess` is
    /// denied to it. Measured — the engine exited on this timeout, and typing
    /// in the Microsoft Store's search box then produced kana and no
    /// candidates, with nothing reported anywhere, because a refused connection
    /// is indistinguishable from "no candidates" (decision 0031).
    ///
    /// So the timeout does not save memory in the common case; it decides
    /// whether sandboxed applications work at all, and it decides it silently
    /// and intermittently. Staying resident is the honest trade, and it is not
    /// a free one: the engine loads the model as soon as it starts rather than
    /// at the first conversion, so what stays resident is the whole of it. A
    /// user who would rather have that memory back sets a timeout here.
    public var idleTimeoutSeconds: Int = 0

    public init() {}

    public static let `default` = EngineSettings()

    /// Whether committed text should re-rank Zenzai's output.
    ///
    /// Personalisation needs a record of what the user typed, so it cannot
    /// outlive the consent that learning represents (decision 0025). Expressed
    /// here rather than at each call site so a future caller cannot check only
    /// half of it.
    public var personalizationActive: Bool {
        learningEnabled && personalizationEnabled
    }

    /// `personalizationAlpha` restricted to a range that cannot do damage.
    ///
    /// A settings file is user-editable, and the value goes straight into a
    /// logit adjustment. Negative would invert the personalisation — confirming
    /// a candidate would push it *down* — and a large one drowns the neural
    /// model out entirely, which looks to the user like conversion has broken.
    public var effectivePersonalizationAlpha: Float {
        Float(min(max(personalizationAlpha, 0), Self.maximumPersonalizationAlpha))
    }

    /// Upper bound on alpha.
    ///
    /// azooKey-Desktop's strongest setting is 1.5, so that is the top of the
    /// range rather than 1.0 — clamping at 1.0 would silently cap the value
    /// its own UI calls "hard".
    public static let maximumPersonalizationAlpha = 1.5
}

/// Filesystem locations the engine uses.
public enum EnginePaths {
    /// Per-user learning data and user dictionary (decision 0024).
    /// Passed to the converter as `memoryDirectoryURL` / `sharedContainerURL`.
    public static var userDataDirectory: URL {
        let base = ProcessInfo.processInfo.environment["LOCALAPPDATA"]
            .map { URL(fileURLWithPath: $0) }
            ?? FileManager.default.homeDirectoryForCurrentUser
        return base.appendingPathComponent("Ohagey", isDirectory: true)
    }

    /// Environment variable that relocates the model, for development only.
    ///
    /// Exists because the shipped location needs administrator rights to write,
    /// which means without this nobody can exercise the Zenzai path on a normal
    /// developer machine. Overriding `ProgramFiles` instead does not work:
    /// Windows repopulates that variable from the registry for every new
    /// process, so a child never sees the override.
    public static let modelPathOverrideVariable = "OHAGEY_MODEL_PATH"

    /// Whether `modelPathOverrideVariable` is honored. **Debug builds only.**
    ///
    /// The engine is launched on demand by whichever client connects first
    /// (decision 0015), which means it inherits *that* application's
    /// environment. Honoring this in a shipped build would let any app in the
    /// session choose the model that the engine — shared by every other app —
    /// loads, and llama.cpp's gguf parser is not a good thing to point at an
    /// attacker-chosen file. Developers build debug, so nothing is lost by
    /// confining it there.
    public static var honorsModelPathOverride: Bool {
        #if DEBUG
        true
        #else
        false
        #endif
    }

    /// Machine-wide model location (decision 0008). The weights contain no
    /// user-specific data, so unlike learning data they live under Program
    /// Files and are shared by every user on the machine.
    public static var modelURL: URL {
        resolveModelURL(environment: ProcessInfo.processInfo.environment)
    }

    /// Split out from `modelURL` so both branches can be tested regardless of
    /// which configuration the tests themselves are built in.
    static func resolveModelURL(
        environment: [String: String],
        honorOverride: Bool = honorsModelPathOverride
    ) -> URL {
        if honorOverride,
           let override = environment[modelPathOverrideVariable],
           !override.isEmpty {
            return URL(fileURLWithPath: override)
        }

        return modelDirectory(environment: environment)
            .appendingPathComponent("ggml-model-Q5_K_M.gguf")
    }

    /// Machine-wide directory holding the Zenzai weights and the base language
    /// model (decisions 0008 / 0034).
    static func modelDirectory(environment: [String: String]) -> URL {
        let base = environment["ProgramFiles"]
            .map { URL(fileURLWithPath: $0) }
            ?? URL(fileURLWithPath: #"C:\Program Files"#)
        return base
            .appendingPathComponent("Ohagey", isDirectory: true)
            .appendingPathComponent("models", isDirectory: true)
    }

    /// Path prefix of the base n-gram language model (decision 0034).
    ///
    /// Beside the Zenzai weights and treated the same way: machine-wide,
    /// containing nothing user-specific, and **fetched at install time rather
    /// than redistributed** — its licence is not stated at its source
    /// (huggingface.co/Miwa-Keita/base_n5_lm), which is exactly the position
    /// decision 0008 already puts the model weights in.
    ///
    /// `EfficientNGram` appends `_c_abc.marisa` and friends, so this stops
    /// before the underscore.
    public static var baseLanguageModelPrefix: String {
        resolveBaseLanguageModelPrefix(environment: ProcessInfo.processInfo.environment)
    }

    /// Development override for the base model, on the same terms as
    /// `OHAGEY_MODEL_PATH` — debug builds only, for the same reason.
    public static let baseLanguageModelOverrideVariable = "OHAGEY_BASE_LM_PATH"

    static func resolveBaseLanguageModelPrefix(
        environment: [String: String],
        honorOverride: Bool = honorsModelPathOverride
    ) -> String {
        if honorOverride,
           let override = environment[baseLanguageModelOverrideVariable],
           !override.isEmpty {
            return override
        }
        return modelDirectory(environment: environment)
            .appendingPathComponent("lm").path
    }

    /// Files inference reads.
    ///
    /// Four, not five: `_c_bc` is needed only to resume *training*, and a base
    /// without it is still perfectly usable for converting. The split is kept
    /// because the two questions have different answers — see
    /// `isBaseLanguageModelResumable`, which is the one personalisation asks.
    public static let baseLanguageModelSuffixes = ["_c_abc", "_r_xbx", "_u_abx", "_u_xbc"]

    /// Whether the base model is installed.
    public static var isBaseLanguageModelAvailable: Bool {
        hasBaseLanguageModel(suffixes: baseLanguageModelSuffixes)
    }

    /// The fifth file, needed only to *continue* training from the base.
    ///
    /// `SwiftTrainer(baseFilePattern:)` loads all five; inference reads four.
    /// Kept as its own list rather than folded into the one above so that a
    /// base model which cannot be resumed from is still perfectly usable for
    /// what it is mostly for.
    public static let baseLanguageModelResumeSuffixes =
        baseLanguageModelSuffixes + ["_c_bc"]

    /// Whether the personal model can be trained *starting from* the base.
    ///
    /// This is the difference between the two ways of building a personal
    /// model, and it decides how the mixing behaves (decision 0034):
    ///
    /// - Trained from nothing, the personal model assigns the smoothing floor
    ///   to every token the user has not typed. Subtracting the base then
    ///   produces a large penalty on the whole rest of the language, which is
    ///   what breaks unrelated conversions.
    /// - Resumed from the base, it starts as a copy of the base and the user's
    ///   text only adds counts. Anything they have not typed keeps the base's
    ///   own probability, the difference is ~0, and there is nothing to
    ///   subtract.
    ///
    /// Ohagey's own base publishes all five, so this is true after a complete
    /// install. It is false for `Miwa-Keita/base_n5_lm`, which publishes four —
    /// one of the two reasons that model was dropped from the installer.
    ///
    /// It is also false after a partial install: the five are five independent
    /// downloads and `download-model.ps1` never fails the installation, so
    /// losing exactly one is an ordinary outcome. The settings app asks *this*
    /// question rather than `isBaseLanguageModelAvailable`, so that a machine
    /// missing only `_c_bc` is not reported as ready.
    public static var isBaseLanguageModelResumable: Bool {
        hasBaseLanguageModel(suffixes: baseLanguageModelResumeSuffixes)
    }

    private static func hasBaseLanguageModel(suffixes: [String]) -> Bool {
        let prefix = baseLanguageModelPrefix
        return suffixes.allSatisfy {
            FileManager.default.fileExists(atPath: "\(prefix)\($0).marisa")
        }
    }

    /// Diagnostic log (decision 0033).
    ///
    /// The engine is normally started by a TSF DLL inside someone else's
    /// process — Notepad, a browser — which has no console. Everything it says
    /// about itself goes nowhere, so a real session leaves no trace at all and
    /// the only reports available are what the user noticed. Written here so
    /// there is something to read afterwards.
    ///
    /// Beside the learning data rather than under `%ProgramFiles%`: this is
    /// per-user, and the engine runs without write access to its own
    /// installation directory.
    public static var logURL: URL {
        userDataDirectory.appendingPathComponent("engine.log")
    }

    /// The model download is allowed to fail at install time (decision 0008);
    /// when it is missing the engine falls back to dictionary-only conversion
    /// rather than refusing to start.
    public static var isModelAvailable: Bool {
        FileManager.default.fileExists(atPath: modelURL.path)
    }

    public static func ensureUserDataDirectoryExists() throws {
        try FileManager.default.createDirectory(
            at: userDataDirectory,
            withIntermediateDirectories: true
        )
    }
}

extension EngineSettings {
    /// Names of the settings that changed but cannot take effect until the
    /// engine restarts.
    ///
    /// Reported rather than silently ignored: a user who flips the backend in
    /// the settings app and sees nothing happen will conclude the setting is
    /// broken. The settings app is expected to say so in its UI too
    /// (decision 0028).
    public func settingsRequiringRestart(comparedTo previous: EngineSettings) -> [String] {
        var names: [String] = []
        // The compute backend is fixed by which llama.cpp DLL the process
        // loaded at startup; nothing short of a new process can change it.
        if backend != previous.backend {
            names.append("backend")
        }
        // The watchdog's countdown is armed once, at startup.
        if idleTimeoutSeconds != previous.idleTimeoutSeconds {
            names.append("idleTimeoutSeconds")
        }
        return names
    }
}
