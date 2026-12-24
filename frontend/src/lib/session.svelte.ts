export type Me = {
  actor: string;
  person_id: string | null;
  has_password: boolean;
  password_login: boolean;
  public_url: string | null;
};

/** `ended`: the server signed this page out, the sign-in page says so. */
export const session = $state<{ me: Me | null; ended: boolean }>({ me: null, ended: false });
