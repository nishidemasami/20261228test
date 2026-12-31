mock_provider "aws" {}
override_data {
  target = data.aws_ssm_parameter.role
  values = { insecure_value = "arn:aws:iam::123456789012:role/test" }
}
override_data {
  target = data.aws_ssm_parameter.endpoint
  values = { insecure_value = "db.example.org" }
}
run "api" {
  command = plan
  variables {
    service_name            = "example"
    stage                   = "develop"
    api_name                = "example-api"
    function_name           = "example-bootstrap"
    lambda_zip              = "main.tf" # Mock plan only exercises artifact hashing.
    cors_origin             = "https://example.org"
    db_role_parameter       = "/test/role"
    dsql_endpoint_parameter = "/test/endpoint"
  }
  assert {
    condition = alltrue([
      aws_apigatewayv2_api.http.protocol_type == "HTTP",
      aws_apigatewayv2_stage.default.default_route_settings[0].throttling_rate_limit == 10,
      aws_apigatewayv2_stage.default.default_route_settings[0].throttling_burst_limit == 100,
    ])
    error_message = "Use HTTP API with the approved route limits."
  }
  assert {
    condition     = aws_apigatewayv2_route.proxy.route_key == "ANY /{proxy+}" && aws_apigatewayv2_integration.lambda.payload_format_version == "2.0" && aws_apigatewayv2_stage.default.auto_deploy
    error_message = "Check the proxy route, HTTP event version and stage."
  }
  assert {
    condition     = aws_lambda_function.api.environment[0].variables["DSQL_ENDPOINT"] == "db.example.org" && aws_ssm_parameter.domain.name == "/develop/example/api/ApiGatewayDomain"
    error_message = "Check the database and review origin wiring."
  }
}

run "preserve_sam_tags" {
  command = plan
  variables {
    service_name            = "example"
    stage                   = "develop"
    api_name                = "example-api"
    function_name           = "example-bootstrap"
    lambda_zip              = "main.tf"
    cors_origin             = "https://example.org"
    db_role_parameter       = "/test/role"
    dsql_endpoint_parameter = "/test/endpoint"
    preserve_sam_tags       = true
    tags = {
      Environment = "develop"
    }
  }
  assert {
    condition = alltrue([
      aws_lambda_function.api.tags["lambda:createdBy"] == "SAM",
      aws_lambda_function.api.tags["Environment"] == "develop",
      aws_apigatewayv2_api.http.tags["httpapi:createdBy"] == "SAM",
      aws_apigatewayv2_stage.default.tags["httpapi:createdBy"] == "SAM",
      aws_ssm_parameter.domain.tags["Environment"] == "develop",
    ])
    error_message = "Preserve SAM-generated and stack tags during import."
  }
}

run "reject_invalid_cors_origin" {
  command = plan
  variables {
    service_name            = "example"
    stage                   = "develop"
    api_name                = "example-api"
    function_name           = "example-bootstrap"
    lambda_zip              = "main.tf"
    cors_origin             = "https://example.org evil"
    db_role_parameter       = "/test/role"
    dsql_endpoint_parameter = "/test/endpoint"
  }
  expect_failures = [
    var.cors_origin,
  ]
}
