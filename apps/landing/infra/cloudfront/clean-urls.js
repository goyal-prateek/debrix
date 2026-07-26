/* eslint-disable no-unused-vars -- CloudFront invokes the global handler. */

function handler(event) {
  var request = event.request;
  var host = request.headers.host.value.toLowerCase();

  if (host === "www.debrix.io") {
    var rawQueryString = request.rawQueryString();
    var querySuffix =
      rawQueryString === undefined ? "" : "?" + rawQueryString;

    return {
      statusCode: 308,
      statusDescription: "Permanent Redirect",
      headers: {
        location: {
          value:
            "https://debrix.io" +
            request.uri +
            querySuffix,
        },
        "cache-control": {
          value: "public, max-age=3600",
        },
      },
    };
  }

  var uri = request.uri;

  if (uri.endsWith("/")) {
    request.uri += "index.html";
  } else if (!uri.split("/").pop().includes(".")) {
    request.uri += "/index.html";
  }

  return request;
}
