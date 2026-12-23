<?php

namespace routes;

use Slim\App;
use Slim\Psr7\Request;
use Slim\Psr7\Response;
use Slim\Routing\RouteCollectorProxy;

/** Tells the download page about the newest release on GitHub. */
class ReleaseRoute
{
    private const REPOSITORY = "Drew-Chase/quay-sftp";
    private const CACHE_SECONDS = 600;
    private const FILE_NAME = '/^quay-sftp-v.+-(windows|macos|linux)-(x86_64|aarch64)([-.].+)$/';

    static function latest(Request $request, Response $response): Response
    {
        $answer = self::cached(self::CACHE_SECONDS);
        if ($answer === null)
        {
            $answer = self::ask();
            if ($answer !== null)
            {
                self::remember($answer);
            }
        }
        // An old answer is better than none while GitHub can't be reached.
        $answer ??= self::cached(PHP_INT_MAX);
        if ($answer === null)
        {
            $answer = ["error" => "GitHub could not be reached."];
            $response = $response->withStatus(502);
        } else
        {
            $response = $response->withHeader('Cache-Control', 'public, max-age=300');
        }
        $response->getBody()->write(json_encode($answer, JSON_UNESCAPED_SLASHES));
        return $response->withHeader('Content-Type', 'application/json');
    }

    /** Null when GitHub gave no usable answer. A repository without a release is an answer too. */
    private static function ask(): ?array
    {
        $context = stream_context_create(["http" => [
            "timeout" => 5,
            "ignore_errors" => true,
            "header" => ["User-Agent: quayapp.com", "Accept: application/vnd.github+json"]
        ]]);
        $body = @file_get_contents("https://api.github.com/repos/" . self::REPOSITORY . "/releases/latest", false, $context);
        if ($body === false)
        {
            return null;
        }
        $status = (int)(explode(" ", $http_response_header[0] ?? "")[1] ?? 0);
        if ($status === 404)
        {
            return ["release" => null];
        }
        $release = json_decode($body, true);
        if ($status !== 200 || !isset($release["tag_name"], $release["assets"]))
        {
            return null;
        }
        return ["release" => self::describe($release)];
    }

    private static function describe(array $release): array
    {
        $files = [];
        $checksums = null;
        foreach ($release["assets"] as $asset)
        {
            if ($asset["name"] === "SHA256SUMS.txt")
            {
                $checksums = $asset["browser_download_url"];
            }
            if (preg_match(self::FILE_NAME, $asset["name"], $parts))
            {
                $files[] = [
                    "name" => $asset["name"],
                    "system" => $parts[1],
                    "processor" => $parts[2],
                    "ending" => $parts[3],
                    "size" => $asset["size"],
                    "url" => $asset["browser_download_url"]
                ];
            }
        }
        return [
            "version" => ltrim($release["tag_name"], "v"),
            "page" => $release["html_url"],
            "published" => $release["published_at"],
            "checksums" => $checksums,
            "files" => $files
        ];
    }

    private static function cache_file(): string
    {
        return sys_get_temp_dir() . "/quayapp-release-" . md5(__DIR__) . ".json";
    }

    private static function cached(int $seconds): ?array
    {
        $file = self::cache_file();
        if (!is_file($file) || time() - filemtime($file) > $seconds)
        {
            return null;
        }
        $answer = json_decode((string)@file_get_contents($file), true);
        return is_array($answer) ? $answer : null;
    }

    private static function remember(array $answer): void
    {
        // A server that can't keep the answer asks GitHub each time.
        @file_put_contents(self::cache_file(), json_encode($answer), LOCK_EX);
    }

    static function configure(App $app): void
    {
        $app->group("/releases", function (RouteCollectorProxy $group)
        {
            $group->get("/latest", [self::class, 'latest']);
        });
    }
}
