<?php
require_once __DIR__ . '/../vendor/autoload.php';

use routes\ReleaseRoute;
use Slim\Exception\HttpException;
use Slim\Factory\AppFactory;
use Slim\Psr7\Request;
use Slim\Psr7\Response;

$app = AppFactory::create();
$app->addRoutingMiddleware();
$app->setBasePath("/api");

// Answers in JSON, and keeps the details of a failure in the server's log.
$errorMiddleware = $app->addErrorMiddleware(false, true, true);
$errorMiddleware->setDefaultErrorHandler(
    function (Request $request, Throwable $exception) use ($app): Response
    {
        $isExpected = $exception instanceof HttpException;
        if (!$isExpected)
        {
            error_log((string)$exception);
        }
        $response = $app->getResponseFactory()->createResponse($isExpected ? $exception->getCode() : 500);
        $response->getBody()->write(json_encode([
            "error" => $isExpected ? $exception->getMessage() : "Something went wrong."
        ]));
        return $response->withHeader('Content-Type', 'application/json');
    }
);

// ENDPOINTS
ReleaseRoute::configure($app);

$app->run();
