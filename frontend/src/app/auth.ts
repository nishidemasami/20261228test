import {
  AuthenticationDetails,
  CognitoUser,
  CognitoUserPool,
  CognitoUserSession,
} from "amazon-cognito-identity-js";

export function authenticate(
  mode: string,
  email: string,
  password: string,
  code: string,
) {
  return new Promise<CognitoUserSession | null>((resolve, reject) => {
    const UserPoolId = process.env.NEXT_PUBLIC_POOL_ID;
    const ClientId = process.env.NEXT_PUBLIC_CLIENT_ID;
    if (!UserPoolId || !ClientId) throw Error("Cognito の設定が必要です");
    const Pool = new CognitoUserPool({
      UserPoolId,
      ClientId,
      Storage: window.sessionStorage,
    });
    const user = new CognitoUser({
      Username: email,
      Pool,
      Storage: window.sessionStorage,
    });
    const finish = (err?: Error) => (err ? reject(err) : resolve(null));
    if (mode === "登録") Pool.signUp(email, password, [], [], finish);
    else if (mode === "確認") user.confirmRegistration(code, false, finish);
    else
      user.authenticateUser(
        new AuthenticationDetails({ Username: email, Password: password }),
        { onSuccess: resolve, onFailure: reject },
      );
  });
}
