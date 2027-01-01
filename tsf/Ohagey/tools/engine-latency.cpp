// How long does a conversion take? (decisions 0015 / 0028)
//
// Reports two numbers that a user feels separately: the first conversion after
// the engine starts, and every one after that.
//
// ── What it is careful about ───────────────────────────────────────────────
//
// Measuring this the obvious way gives answers up to ten times too good
// (docs/local-setup.md, "計測でハマった点"). So:
//
//   - no reading is converted twice in one engine's lifetime,
//   - nothing is learned: commits are sent with learning off, against a scratch
//     profile, so an earlier reading cannot make a later one faster,
//   - only the round trip is timed, never the launch of a process.
//
// The commit is there because it is what really comes between two conversions,
// and it leaves the converter in a different state from another conversion.
//
// ── What it does not do ────────────────────────────────────────────────────
//
// Fail. The numbers belong to the machine as much as to the engine, and a CI
// runner is neither fast nor constant. Exit code 0 means it measured; anything
// else means it could not. Compare two engines on one machine, by pointing
// OHAGEY_ENGINE_PATH at each in turn.
//
// "Cold" here is a new process, not a rebooted machine: the files are probably
// still in the file cache from the run before.
//
// Build and run: tsf/Ohagey/tools/build-and-run-latency.ps1

#include "../OhageyProtocol.h"

#include <windows.h>

#include <algorithm>
#include <cstdio>
#include <string>
#include <vector>

using namespace Ohagey;

namespace
{
    // What the text service asks for (0 is "engine default" on the wire).
    const uint32_t kNBest = 0;

    // Long enough for the engine to finish anything it does on its own at
    // startup, and about as long as it takes someone to type a word. The
    // shortest gap in a real log between the engine starting and the first
    // conversion was 2.1 seconds.
    const DWORD kSettleMs = 3000;

    // Stops the warm section on a slow machine. The percentiles then cover
    // fewer readings, which is reported.
    const double kWarmBudgetMs = 45000;

    const int kColdRounds = 3;

    // The round trip alone: what the client costs, without the conversion.
    // The Rust version has the same row, to compare the two.
    const int kPings = 1000;

    struct Group
    {
        const char* name;
        std::vector<const wchar_t*> readings;
    };

    // Grouped by length because length is what the time depends on: a longer
    // reading takes both more dictionary work and more inference steps.
    const std::vector<Group>& WarmGroups()
    {
        static const std::vector<Group> groups = {
            { "2-3 characters", {
                L"はし", L"あめ", L"かわ", L"そら", L"いぬ", L"みち", L"ほん", L"ゆき",
                L"さくら", L"てがみ", L"でんわ", L"くるま", L"しごと", L"りんご", L"とけい", L"まくら" } },
            { "4-7 characters", {
                L"がっこう", L"かいぎしつ", L"しんかんせん", L"としょかん", L"れいぞうこ", L"でんしれんじ",
                L"きかんしえん", L"こうじょう", L"たいふう", L"けんきゅう", L"せつめいしょ", L"ゆうびんきょく",
                L"はなしあい", L"おもいだす", L"しんぶんし", L"ちゅうしゃ" } },
            { "8-14 characters", {
                L"あしたはやすみです", L"えきまでむかえにいく", L"しりょうをおくりました",
                L"でんしゃがおくれている", L"かいぎのじかんをかえる", L"まどをあけてください",
                L"ばんごはんをつくった", L"あたらしいくつをかう", L"にもつがとどきました",
                L"としょかんでべんきょう", L"はるになるとあたたかい", L"いすにすわってまつ" } },
            { "15+ characters", {
                L"らいしゅうのよていをかくにんしてください",
                L"ともだちといっしょにえいがをみにいきました",
                L"このもんだいのこたえをおしえてほしいです",
                L"あさはやくおきてこうえんをさんぽしました",
                L"しんせいしょになまえとじゅうしょをかく",
                L"うみのちかくにあるちいさなまちにすんでいる" } },
        };
        return groups;
    }

    // One per engine, all of the same length, and none of them used above.
    const wchar_t* const kColdReadings[2][kColdRounds] = {
        { L"やさい", L"つくえ", L"かがみ" },
        { L"さかな", L"めがね", L"はさみ" },
    };

    void Say(const char* label, const std::wstring& value)
    {
        printf("%s", label);
        const int bytes = WideCharToMultiByte(CP_UTF8, 0, value.c_str(), -1, nullptr, 0, nullptr, nullptr);
        if (bytes > 0)
        {
            std::string utf8(static_cast<size_t>(bytes), '\0');
            WideCharToMultiByte(CP_UTF8, 0, value.c_str(), -1, &utf8[0], bytes, nullptr, nullptr);
            printf("%s", utf8.c_str());
        }
        printf("\n");
    }

    bool RemoveTree(const std::wstring& path)
    {
        WIN32_FIND_DATAW found = {};
        const std::wstring pattern = path + L"\\*";
        HANDLE handle = FindFirstFileW(pattern.c_str(), &found);
        if (handle == INVALID_HANDLE_VALUE) return RemoveDirectoryW(path.c_str()) != 0;

        do
        {
            const std::wstring name = found.cFileName;
            if (name == L"." || name == L"..") continue;
            const std::wstring child = path + L"\\" + name;
            if (found.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) RemoveTree(child);
            else DeleteFileW(child.c_str());
        } while (FindNextFileW(handle, &found));

        FindClose(handle);
        return RemoveDirectoryW(path.c_str()) != 0;
    }

    double NowMs()
    {
        static LARGE_INTEGER frequency = {};
        if (frequency.QuadPart == 0) QueryPerformanceFrequency(&frequency);
        LARGE_INTEGER now = {};
        QueryPerformanceCounter(&now);
        return now.QuadPart * 1000.0 / frequency.QuadPart;
    }

    // Nearest rank: always a time that was really measured.
    double Percentile(std::vector<double> values, double fraction)
    {
        if (values.empty()) return 0;
        std::sort(values.begin(), values.end());
        size_t rank = static_cast<size_t>(fraction * static_cast<double>(values.size()) + 0.9999);
        if (rank < 1) rank = 1;
        if (rank > values.size()) rank = values.size();
        return values[rank - 1];
    }

    void Report(const char* name, const std::vector<double>& values)
    {
        if (values.empty())
        {
            printf("  %-28s   not measured\n", name);
            return;
        }
        printf("  %-28s   n %3zu   p50 %6.0f   p95 %6.0f   max %6.0f\n", name, values.size(),
               Percentile(values, 0.50), Percentile(values, 0.95),
               *std::max_element(values.begin(), values.end()));
    }

    // An engine this harness started, ended when it goes out of scope.
    //
    // Started here rather than by EngineClient so that there is a handle to end
    // it with: a cold start needs a new process each time, and stopping one by
    // name could stop someone else's.
    class Engine
    {
    public:
        Engine() = default;
        ~Engine()
        {
            if (!_process) return;
            TerminateProcess(_process, 0);
            WaitForSingleObject(_process, 10000);
            CloseHandle(_process);
        }
        Engine(const Engine&) = delete;
        Engine& operator=(const Engine&) = delete;

        // Starts it and connects. The connection is made as soon as there is
        // something to connect to, so that "right away" means it.
        bool Start(EngineClient* client)
        {
            std::wstring path;
            if (!EngineClient::EnginePath(&path)) return false;
            std::wstring commandLine = L"\"" + path + L"\"";

            STARTUPINFOW startup = {};
            startup.cb = sizeof(startup);
            PROCESS_INFORMATION process = {};
            if (!CreateProcessW(path.c_str(), &commandLine[0], nullptr, nullptr, FALSE,
                                CREATE_NO_WINDOW, nullptr, nullptr, &startup, &process))
            {
                printf("could not start the engine (error %lu)\n", GetLastError());
                Say("  ", path);
                return false;
            }
            CloseHandle(process.hThread);
            _process = process.hProcess;

            std::wstring pipe;
            if (!EngineClient::PipeName(&pipe)) return false;
            const double deadline = NowMs() + 60000;
            while (NowMs() < deadline)
            {
                // Asked first, because Connect starts an engine of its own when
                // the pipe is not there yet.
                if (WaitNamedPipeW(pipe.c_str(), NMPWAIT_NOWAIT) && client->Connect()) return true;
                if (WaitForSingleObject(_process, 5) == WAIT_OBJECT_0)
                {
                    printf("the engine exited while starting\n");
                    return false;
                }
            }
            printf("the engine never started listening\n");
            return false;
        }

    private:
        HANDLE _process = nullptr;
    };

    // Milliseconds for one conversion, or a negative number if it failed.
    double TimeConvert(EngineClient& client, const std::wstring& reading, ConvertResult* result)
    {
        const double started = NowMs();
        const CallResult call = client.Convert(reading, kNBest, L"", result);
        const double elapsed = NowMs() - started;
        return call == CallResult::Ok ? elapsed : -1;
    }
}

int wmain()
{
    SetConsoleOutputCP(CP_UTF8);
    // CI shows the output as it arrives, and a run that dies halfway should not
    // take what it had already measured with it.
    setvbuf(stdout, nullptr, _IONBF, 0);

    wchar_t temp[MAX_PATH] = {};
    GetTempPathW(MAX_PATH, temp);
    const std::wstring scratch = std::wstring(temp) + L"ohagey-latency";
    RemoveTree(scratch);
    CreateDirectoryW(scratch.c_str(), nullptr);
    SetEnvironmentVariableW(L"LOCALAPPDATA", scratch.c_str());
    Say("scratch profile: ", scratch);

    std::wstring path;
    if (EngineClient::EnginePath(&path)) Say("engine: ", path);

    {
        std::wstring pipe;
        EngineClient::PipeName(&pipe);
        if (WaitNamedPipeW(pipe.c_str(), NMPWAIT_NOWAIT) || GetLastError() != ERROR_FILE_NOT_FOUND)
        {
            printf("An engine is already running. Close it first: this needs to start its\n"
                   "own, several times over, against a scratch profile.\n");
            return 1;
        }
    }

    // ── The first conversion ────────────────────────────────────────────────
    //
    // Twice over, because the engine can use the time between starting and
    // being asked. Right away is the worst case; after a pause is what someone
    // gets who switched to the IME and then typed a word.
    std::vector<double> first[2];
    bool zenzai = false;
    for (int settled = 0; settled < 2; ++settled)
    {
        for (int round = 0; round < kColdRounds; ++round)
        {
            Engine engine;
            EngineClient client;
            if (!engine.Start(&client)) return 2;
            if (settled) Sleep(kSettleMs);

            ConvertResult result;
            const double ms = TimeConvert(client, kColdReadings[settled][round], &result);
            if (ms < 0)
            {
                printf("the first conversion failed\n");
                return 2;
            }
            first[settled].push_back(ms);
            zenzai = result.zenzaiUsed;
        }
    }

    // ── Every one after that ────────────────────────────────────────────────
    std::vector<std::vector<double>> warm;
    std::vector<double> all;
    std::vector<double> commits;
    std::vector<double> pings;
    bool ranOut = false;
    {
        Engine engine;
        EngineClient client;
        if (!engine.Start(&client)) return 2;
        Sleep(kSettleMs);
        ConvertResult discarded;
        if (TimeConvert(client, L"はじめ", &discarded) < 0)
        {
            printf("the engine stopped answering\n");
            return 2;
        }

        // Round robin over the groups, so that running out of time shortens
        // each of them rather than losing the last.
        const std::vector<Group>& groups = WarmGroups();
        warm.resize(groups.size());
        size_t longest = 0;
        for (const Group& group : groups) longest = (std::max)(longest, group.readings.size());

        const double deadline = NowMs() + kWarmBudgetMs;
        for (size_t i = 0; i < longest && !ranOut; ++i)
        {
            for (size_t g = 0; g < groups.size(); ++g)
            {
                if (i >= groups[g].readings.size()) continue;
                if (NowMs() > deadline)
                {
                    ranOut = true;
                    break;
                }

                const std::wstring reading = groups[g].readings[i];
                ConvertResult result;
                const double ms = TimeConvert(client, reading, &result);
                if (ms < 0)
                {
                    printf("a conversion failed\n");
                    return 2;
                }
                warm[g].push_back(ms);
                all.push_back(ms);

                if (result.candidates.empty()) continue;
                const double started = NowMs();
                if (client.Commit(reading, result.candidates[0].text, false) == CallResult::Ok)
                {
                    commits.push_back(NowMs() - started);
                }
            }
        }

        for (int i = 0; i < kPings; ++i)
        {
            PingResult pong;
            const double started = NowMs();
            if (client.Ping(&pong) == CallResult::Ok) pings.push_back((NowMs() - started) * 1000);
        }
    }

    RemoveTree(scratch);

    printf("\nZenzai: %s\n", zenzai
        ? "in use"
        : "NOT in use, so these are dictionary-only times and say nothing about a real install");

    printf("\nfirst conversion of a new engine (ms, %d engines each)\n", kColdRounds);
    Report("asked right away", first[0]);
    Report("asked 3 seconds later", first[1]);

    printf("\nafter that (ms, every reading different)\n");
    for (size_t g = 0; g < warm.size(); ++g) Report(WarmGroups()[g].name, warm[g]);
    Report("all", all);
    Report("commit", commits);
    printf("\nthe round trip alone (microseconds)\n");
    Report("ping", pings);
    if (ranOut) printf("  stopped early: this machine is too slow for the whole list\n");

    return 0;
}
