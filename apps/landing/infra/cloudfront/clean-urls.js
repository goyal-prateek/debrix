/* eslint-disable no-unused-vars -- CloudFront invokes the global handler. */

function serializeQueryString(querystring) {
  var pairs = [];

  for (var key in querystring) {
    var parameter = querystring[key];
    var values = parameter.multiValue || [parameter];

    for (var index = 0; index < values.length; index += 1) {
      var encodedKey = encodeURIComponent(key);
      var value = values[index].value;
      pairs.push(
        value === ""
          ? encodedKey
          : encodedKey + "=" + encodeURIComponent(value),
      );
    }
  }

  return pairs.length ? "?" + pairs.join("&") : "";
}

function handler(event) {
  var request = event.request;
  var host = request.headers.host.value.toLowerCase();

  if (host === "www.debrix.io") {
    return {
      statusCode: 308,
      statusDescription: "Permanent Redirect",
      headers: {
        location: {
          value:
            "https://debrix.io" +
            request.uri +
            serializeQueryString(request.querystring),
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
